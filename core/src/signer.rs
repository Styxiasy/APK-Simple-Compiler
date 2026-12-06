//! v1 (JAR) signing for APKs, fully self-contained.
//!
//! The keystore is two PEM files the app manages itself (no password, no
//! ceremony): a PKCS#8 private key and a self-signed X.509 certificate.
//! Signing emits META-INF/MANIFEST.MF, META-INF/CERT.SF and a PKCS#7
//! SignedData block (META-INF/CERT.EC) that Android verifies on install.
//!
//! توقيع APK بنظام v1 (JAR) دون أي أدوات خارجية: إدارة المفتاح، وإنتاج ملفات
//! MANIFEST.MF و CERT.SF، وكتلة PKCS#7 التي يتحقق منها Android عند التثبيت.

use crate::der;
use anyhow::{Context, Result};
use base64::Engine;
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Keystore {
    pub key_pem: String,
    pub cert_pem: String,
    pub cert_der: Vec<u8>,
}

pub fn key_paths(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join("key.pem"), dir.join("cert.pem"))
}

/// Load the app-managed keystore, creating it on first run.
pub fn load_or_create(dir: &Path) -> Result<(Keystore, bool)> {
    let (key_path, cert_path) = key_paths(dir);
    if key_path.exists() && cert_path.exists() {
        let key_pem = fs::read_to_string(&key_path).context("read key.pem")?;
        let cert_pem = fs::read_to_string(&cert_path).context("read cert.pem")?;
        let cert_der = pem_decode(&cert_pem, "CERTIFICATE")?;
        return Ok((
            Keystore {
                key_pem,
                cert_pem,
                cert_der,
            },
            false,
        ));
    }
    fs::create_dir_all(dir).context("create keystore dir")?;
    let (key_pem, cert_pem) = generate()?;
    fs::write(&key_path, &key_pem).context("write key.pem")?;
    fs::write(&cert_path, &cert_pem).context("write cert.pem")?;
    let cert_der = pem_decode(&cert_pem, "CERTIFICATE")?;
    Ok((
        Keystore {
            key_pem,
            cert_pem,
            cert_der,
        },
        true,
    ))
}

fn generate() -> Result<(String, String)> {
    use rcgen::{CertificateParams, DistinguishedName, DnType, IsCa, KeyPair, KeyUsagePurpose};
    let mut params = CertificateParams::new(Vec::<String>::new())?;
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, "APK Simple Recompiler");
    params.distinguished_name = dn;
    params.is_ca = IsCa::NoCa;
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.not_before = rcgen::date_time_ymd(2024, 1, 1);
    params.not_after = rcgen::date_time_ymd(2074, 12, 31);
    let key_pair = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
    let cert = params.self_signed(&key_pair)?;
    Ok((key_pair.serialize_pem(), cert.pem()))
}

pub fn pem_decode(pem: &str, tag: &str) -> Result<Vec<u8>> {
    let begin = format!("-----BEGIN {tag}-----");
    let end = format!("-----END {tag}-----");
    let body = pem
        .split(&begin)
        .nth(1)
        .and_then(|r| r.split(&end).next())
        .with_context(|| format!("no {tag} block in PEM"))?;
    let b64: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    Ok(base64::engine::general_purpose::STANDARD.decode(b64)?)
}

/// SHA-256 fingerprint of the certificate, colon-separated hex (for logs).
pub fn cert_fingerprint(cert_der: &[u8]) -> String {
    let h = Sha256::digest(cert_der);
    h.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn b64(data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(data)
}

/// Append a manifest/SF header line wrapped to 72 bytes with CRLF and
/// single-space continuations, per the JAR manifest spec.
fn push_wrapped(out: &mut Vec<u8>, line: &[u8]) {
    let mut i = 0;
    let mut chunk = 72;
    while i < line.len() {
        let end = (i + chunk).min(line.len());
        if i > 0 {
            out.push(b' ');
        }
        out.extend_from_slice(&line[i..end]);
        out.extend_from_slice(b"\r\n");
        i = end;
        chunk = 71;
    }
}

pub struct SignedMeta {
    pub manifest: Vec<u8>,
    pub cert_sf: Vec<u8>,
    pub cert_ec: Vec<u8>,
}

/// Build MANIFEST.MF, CERT.SF and the PKCS#7 signature block for the given
/// (entry name, uncompressed sha256) pairs, in zip order.
pub fn build_signed_meta(entries: &[(String, [u8; 32])], ks: &Keystore) -> Result<SignedMeta> {
    // MANIFEST.MF
    let mut manifest: Vec<u8> = Vec::new();
    manifest.extend_from_slice(b"Manifest-Version: 1.0\r\n");
    manifest.extend_from_slice(b"Created-By: 1.0 (APK Simple Recompiler)\r\n");
    manifest.extend_from_slice(b"\r\n");
    let mut section_bytes: Vec<(String, Vec<u8>)> = Vec::new();
    for (name, digest) in entries {
        let mut s: Vec<u8> = Vec::new();
        push_wrapped(&mut s, format!("Name: {name}").as_bytes());
        push_wrapped(&mut s, format!("SHA-256-Digest: {}", b64(digest)).as_bytes());
        s.extend_from_slice(b"\r\n");
        manifest.extend_from_slice(&s);
        section_bytes.push((name.clone(), s));
    }

    // CERT.SF
    let mut sf: Vec<u8> = Vec::new();
    sf.extend_from_slice(b"Signature-Version: 1.0\r\n");
    sf.extend_from_slice(b"Created-By: 1.0 (APK Simple Recompiler)\r\n");
    push_wrapped(
        &mut sf,
        format!("SHA-256-Digest-Manifest: {}", b64(&sha256(&manifest))).as_bytes(),
    );
    sf.extend_from_slice(b"\r\n");
    for (name, section) in &section_bytes {
        push_wrapped(&mut sf, format!("Name: {name}").as_bytes());
        push_wrapped(
            &mut sf,
            format!("SHA-256-Digest: {}", b64(&sha256(section))).as_bytes(),
        );
        sf.extend_from_slice(b"\r\n");
    }

    let cert_ec = pkcs7_sign(&sf, ks)?;

    Ok(SignedMeta {
        manifest,
        cert_sf: sf,
        cert_ec,
    })
}

/// Extract issuer Name and serial number (both as full TLVs) from a cert.
fn issuer_and_serial(cert_der: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
    let (t, cert_content, _) = der::read_tlv(cert_der)?;
    if t != 0x30 {
        anyhow::bail!("cert: expected SEQUENCE");
    }
    let (t, tbs_content, _) = der::read_tlv(cert_content)?;
    if t != 0x30 {
        anyhow::bail!("cert: expected TBSCertificate SEQUENCE");
    }
    let mut p = tbs_content;
    // optional [0] EXPLICIT version
    let (t, _, rest) = der::read_tlv(p)?;
    if t == 0xA0 {
        p = rest;
    }
    // serialNumber INTEGER (keep whole TLV)
    let (_, _, rest) = der::read_tlv(p)?;
    let serial = p[..p.len() - rest.len()].to_vec();
    p = rest;
    // signature AlgorithmIdentifier (skip)
    let (_, _, rest) = der::read_tlv(p)?;
    p = rest;
    // issuer Name (keep whole TLV)
    let (_, _, rest) = der::read_tlv(p)?;
    let issuer = p[..p.len() - rest.len()].to_vec();
    Ok((issuer, serial))
}

/// Build a PKCS#7 SignedData (detached, signedAttrs) over `content`.
fn pkcs7_sign(content: &[u8], ks: &Keystore) -> Result<Vec<u8>> {
    const OID_DATA: &[u64] = &[1, 2, 840, 113549, 1, 7, 1];
    const OID_SIGNED_DATA: &[u64] = &[1, 2, 840, 113549, 1, 7, 2];
    const OID_SHA256: &[u64] = &[2, 16, 840, 1, 101, 3, 4, 2, 1];
    const OID_ECDSA_SHA256: &[u64] = &[1, 2, 840, 10045, 4, 3, 2];
    const OID_CONTENT_TYPE: &[u64] = &[1, 2, 840, 113549, 1, 9, 3];
    const OID_MESSAGE_DIGEST: &[u64] = &[1, 2, 840, 113549, 1, 9, 4];

    let digest = sha256(content);

    // authenticated attributes
    let attr_content_type = der::seq(&[&der::oid(OID_CONTENT_TYPE), &der::set_of(vec![der::oid(OID_DATA)])]);
    let attr_message_digest =
        der::seq(&[&der::oid(OID_MESSAGE_DIGEST), &der::set_of(vec![der::octet(&digest)])]);
    // content of the SET OF attributes (sorted happens inside set_of for the
    // message form; for signing we need the canonical sorted content too)
    let mut attrs = vec![attr_content_type, attr_message_digest];
    attrs.sort();
    let attrs_content: Vec<u8> = attrs.concat();
    // PKCS#7 signs the DER encoding of the SET OF (tag 0x31) ...
    let to_sign = der::tlv(0x31, &attrs_content);

    let signing_key = SigningKey::from_pkcs8_pem(&ks.key_pem).context("load keypair")?;
    let sig: Signature = signing_key.sign(&to_sign);
    let sig_der = sig.to_der().as_bytes().to_vec();

    let (issuer, serial) = issuer_and_serial(&ks.cert_der)?;

    let signer_info = der::seq(&[
        &der::integer_u32(1),
        &der::seq(&[&issuer, &serial]),
        &der::seq(&[&der::oid(OID_SHA256), &der::null()]),
        &der::context(0, &attrs_content), // [0] IMPLICIT signedAttrs
        &der::seq(&[&der::oid(OID_ECDSA_SHA256)]),
        &der::octet(&sig_der),
    ]);

    let signed_data = der::seq(&[
        &der::integer_u32(1),
        &der::set_of(vec![der::seq(&[&der::oid(OID_SHA256), &der::null()])]),
        &der::seq(&[&der::oid(OID_DATA)]), // detached content
        &der::context(0, &ks.cert_der),   // [0] IMPLICIT certificates
        &der::set_of(vec![signer_info]),
    ]);

    Ok(der::seq(&[
        &der::oid(OID_SIGNED_DATA),
        &der::context(0, &signed_data),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keystore_roundtrip_and_meta() {
        let dir = std::env::temp_dir().join(format!("apkcore-ks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (ks, created) = load_or_create(&dir).unwrap();
        assert!(created);
        let (ks2, created2) = load_or_create(&dir).unwrap();
        assert!(!created2);
        assert_eq!(ks.cert_der, ks2.cert_der);
        let _ = fs::remove_dir_all(&dir);

        let entries = vec![
            ("AndroidManifest.xml".to_string(), sha256(b"manifest")),
            ("assets/www/index.html".to_string(), sha256(b"<html/>")),
        ];
        let meta = build_signed_meta(&entries, &ks).unwrap();
        let m = String::from_utf8_lossy(&meta.manifest);
        assert!(m.contains("Manifest-Version: 1.0\r\n"));
        assert!(m.contains("Name: assets/www/index.html\r\n"));
        // every physical line <= 72 bytes
        for line in m.split("\r\n") {
            assert!(line.len() <= 72, "line too long: {line}");
        }
        let (t, _, _) = der::read_tlv(&meta.cert_ec).unwrap();
        assert_eq!(t, 0x30);
    }
}

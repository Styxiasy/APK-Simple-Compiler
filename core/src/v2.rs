//! APK Signature Scheme v2: inserts an APK Signing Block before the central
//! directory. Required by Android 11+ for apps targeting SDK 30 or newer.
//!
//! نظام APK Signature Scheme v2: إدراج كتلة APK Signing Block قبل central
//! directory. مطلوب في Android 11 وما بعده للتطبيقات التي تستهدف SDK 30 أو أحدث.

use crate::der;
use crate::signer::Keystore;
use anyhow::{bail, Context, Result};
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey;
use sha2::{Digest, Sha256};

const ALGO_ECDSA_P256_SHA256: u32 = 0x0201;
const V2_ID: u32 = 0x7109_871a;
const CHUNK: usize = 1 << 20;

fn u32le(n: u32) -> [u8; 4] {
    n.to_le_bytes()
}
fn u64le(n: u64) -> [u8; 8] {
    n.to_le_bytes()
}
fn lp(data: &[u8]) -> Vec<u8> {
    let mut v = u32le(data.len() as u32).to_vec();
    v.extend_from_slice(data);
    v
}

fn rd32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

/// SubjectPublicKeyInfo (full TLV) of a certificate.
fn spki_of(cert_der: &[u8]) -> Result<Vec<u8>> {
    let (_, cert, _) = der::read_tlv(cert_der)?;
    let (_, tbs, _) = der::read_tlv(cert)?;
    let mut p = tbs;
    let (t, _, rest) = der::read_tlv(p)?;
    if t == 0xA0 {
        p = rest;
    }
    // serial, sigalg, issuer, validity, subject
    for _ in 0..5 {
        let (_, _, rest) = der::read_tlv(p)?;
        p = rest;
    }
    let (_, _, rest) = der::read_tlv(p)?;
    Ok(p[..p.len() - rest.len()].to_vec())
}

fn chunked_digest(parts: &[&[u8]]) -> [u8; 32] {
    let mut chunk_digests: Vec<[u8; 32]> = Vec::new();
    for part in parts {
        for c in part.chunks(CHUNK) {
            let mut h = Sha256::new();
            h.update([0xa5]);
            h.update(u32le(c.len() as u32));
            h.update(c);
            chunk_digests.push(h.finalize().into());
        }
    }
    let mut h = Sha256::new();
    h.update([0x5a]);
    h.update(u32le(chunk_digests.len() as u32));
    for d in &chunk_digests {
        h.update(d);
    }
    h.finalize().into()
}

/// Takes a complete zip (no signing block yet) and returns it with a v2
/// signing block inserted.
pub fn add_v2_signature(zip: &[u8], ks: &Keystore) -> Result<Vec<u8>> {
    // locate EOCD
    let mut eocd = None;
    for i in (0..zip.len().saturating_sub(21)).rev() {
        if rd32(zip, i) == 0x0605_4b50 {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd.context("EOCD not found")?;
    let cd_off = rd32(zip, eocd + 16) as usize;
    if cd_off > eocd {
        bail!("bad central directory offset");
    }
    let entries = &zip[..cd_off];
    let cd = &zip[cd_off..eocd];
    let eocd_bytes = &zip[eocd..];
    // EOCD as seen by the digest: cd offset points at the signing block start,
    // which is the same value as the unsigned offset (block replaces nothing).
    let digest = chunked_digest(&[entries, cd, eocd_bytes]);

    // signed data
    let digests = lp(&[u32le(ALGO_ECDSA_P256_SHA256).to_vec(), lp(&digest)].concat());
    let digests_seq = lp(&digests);
    let certs_seq = lp(&lp(&ks.cert_der));
    let attrs = lp(&[]);
    let signed_data: Vec<u8> = [digests_seq, certs_seq, attrs].concat();

    let sk = SigningKey::from_pkcs8_pem(&ks.key_pem).context("load key")?;
    let sig: Signature = sk.sign(&signed_data);
    let sig_der = sig.to_der().as_bytes().to_vec();
    let sigs = lp(&lp(&[u32le(ALGO_ECDSA_P256_SHA256).to_vec(), lp(&sig_der)].concat()));
    let pubkey = lp(&spki_of(&ks.cert_der)?);

    let signer = [lp(&signed_data), sigs, pubkey].concat();
    let signers = lp(&lp(&signer));

    // signing block
    let pair_len = 4 + signers.len();
    let mut pairs = Vec::new();
    pairs.extend_from_slice(&u64le(pair_len as u64));
    pairs.extend_from_slice(&u32le(V2_ID));
    pairs.extend_from_slice(&signers);
    let block_size = (pairs.len() + 8 + 16) as u64;
    let mut block = Vec::new();
    block.extend_from_slice(&u64le(block_size));
    block.extend_from_slice(&pairs);
    block.extend_from_slice(&u64le(block_size));
    block.extend_from_slice(b"APK Sig Block 42");

    let mut out = Vec::with_capacity(zip.len() + block.len());
    out.extend_from_slice(entries);
    out.extend_from_slice(&block);
    out.extend_from_slice(cd);
    let new_eocd_pos = out.len();
    out.extend_from_slice(eocd_bytes);
    let new_cd_off = (cd_off + block.len()) as u32;
    out[new_eocd_pos + 16..new_eocd_pos + 20].copy_from_slice(&new_cd_off.to_le_bytes());
    Ok(out)
}

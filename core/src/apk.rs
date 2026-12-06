//! Building signed APKs: swap assets inside an existing APK, or wrap loose
//! HTML/JSON files into a complete APK using a prebuilt WebView template.
//!
//! بناء ملفات APK موقَّعة: استبدال الأصول داخل ملف APK موجود، أو تحويل ملفات
//! HTML و JSON إلى ملف APK كامل باستخدام قالب WebView مُضمَّن في البرنامج.

use crate::signer;
use crate::zipw::{self, OutEntry, Source, ZipFile};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Warn {
    /// Swap target has no assets/ folder at all.
    NoAssetsDir,
    /// APK is code-only (dex, no assets): real decompilation territory.
    DexNoAssets,
    /// Swap always replaces the original developer signature.
    SignatureReplaced,
    /// entries replaced by user files
    Replaced(usize),
    /// entries added
    Added(usize),
    /// wrap mode: no index.html in the chosen folder
    NoIndexHtml,
}

pub struct Outcome {
    pub output_path: PathBuf,
    pub warnings: Vec<Warn>,
    pub entries_total: usize,
    pub cert_fingerprint: String,
}

pub struct ApkInfo {
    pub entries: usize,
    pub size_bytes: u64,
    pub has_assets_dir: bool,
    pub has_dex: bool,
    pub has_native_libs: bool,
}

pub fn inspect_apk(path: &Path) -> Result<ApkInfo> {
    let data = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let zf = zipw::parse(data)?;
    let mut info = ApkInfo {
        entries: zf.entries.len(),
        size_bytes: 0,
        has_assets_dir: false,
        has_dex: false,
        has_native_libs: false,
    };
    info.size_bytes = fs::metadata(path)?.len();
    for e in &zf.entries {
        if e.name.starts_with("assets/") {
            info.has_assets_dir = true;
        }
        if e.name.ends_with(".dex") {
            info.has_dex = true;
        }
        if e.name.ends_with(".so") {
            info.has_native_libs = true;
        }
    }
    Ok(info)
}

fn is_signature_file(name: &str) -> bool {
    if !name.starts_with("META-INF/") {
        return false;
    }
    let upper = name.to_ascii_uppercase();
    upper.ends_with(".SF")
        || upper.ends_with(".RSA")
        || upper.ends_with(".DSA")
        || upper.ends_with(".EC")
        || upper == "META-INF/MANIFEST.MF"
}

/// Recursively collect the user's folder as (zip-style relative path, bytes).
fn collect_user_files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).with_context(|| format!("read dir {}", d.display()))? {
            let entry = entry?;
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                let rel = p
                    .strip_prefix(dir)
                    .unwrap()
                    .iter()
                    .map(|c| c.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.insert(rel, fs::read(&p).with_context(|| format!("read {}", p.display()))?);
            }
        }
    }
    Ok(out)
}

fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

struct Assembly {
    out_entries: Vec<OutEntry>,
    /// (name, sha256 of uncompressed) for every entry, in zip order
    digest_list: Vec<(String, [u8; 32])>,
}

/// Merge preserved APK entries with user files, produce signing digests.
fn assemble(
    zf: &ZipFile,
    user_files: &BTreeMap<String, Vec<u8>>,
    target_prefix: &str,
) -> Result<Assembly> {
    let mut out_entries: Vec<OutEntry> = Vec::new();
    let mut digest_list: Vec<(String, [u8; 32])> = Vec::new();
    let mut remaining: BTreeMap<String, Vec<u8>> = user_files
        .iter()
        .map(|(rel, bytes)| (format!("{target_prefix}{rel}"), bytes.clone()))
        .collect();

    for e in &zf.entries {
        if is_signature_file(&e.name) {
            continue;
        }
        if let Some(bytes) = remaining.remove(&e.name) {
            // replaced by a user file
            digest_list.push((e.name.clone(), sha256(&bytes)));
            out_entries.push(OutEntry {
                name: e.name.clone(),
                source: Source::Bytes(bytes),
                force_stored: e.name.ends_with(".arsc"),
            });
        } else {
            // preserved: copy raw compressed data through
            let raw = zf.raw_compressed(e)?;
            let plain = zf.uncompressed(e)?; // needed for the v1 digest
            digest_list.push((e.name.clone(), sha256(&plain)));
            out_entries.push(OutEntry {
                name: e.name.clone(),
                source: Source::Raw {
                    method: e.method,
                    crc32: e.crc32,
                    comp: raw,
                    uncomp_size: e.uncomp_size,
                },
                force_stored: false,
            });
        }
    }

    let added = remaining.len();
    for (name, bytes) in remaining {
        digest_list.push((name.clone(), sha256(&bytes)));
        out_entries.push(OutEntry {
            name,
            source: Source::Bytes(bytes),
            force_stored: false,
        });
    }
    let _ = added;
    Ok(Assembly {
        out_entries,
        digest_list,
    })
}

fn sign_and_write(
    mut asm: Assembly,
    out_path: &Path,
    ks_dir: &Path,
) -> Result<(usize, String)> {
    let (ks, _created) = signer::load_or_create(ks_dir)?;
    let meta = signer::build_signed_meta(&asm.digest_list, &ks)?;
    asm.out_entries.push(OutEntry {
        name: "META-INF/MANIFEST.MF".into(),
        source: Source::Bytes(meta.manifest),
        force_stored: false,
    });
    asm.out_entries.push(OutEntry {
        name: "META-INF/CERT.SF".into(),
        source: Source::Bytes(meta.cert_sf),
        force_stored: false,
    });
    asm.out_entries.push(OutEntry {
        name: "META-INF/CERT.EC".into(),
        source: Source::Bytes(meta.cert_ec),
        force_stored: false,
    });
    let total = asm.out_entries.len();
    let zip = zipw::write(asm.out_entries)?;
    let zip = crate::v2::add_v2_signature(&zip, &ks)?;
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_path, &zip).with_context(|| format!("write {}", out_path.display()))?;
    Ok((total, signer::cert_fingerprint(&ks.cert_der)))
}

/// Mode 1: replace/add assets inside an existing APK and re-sign it.
pub fn build_swap(
    apk_path: &Path,
    assets_dir: &Path,
    out_dir: &Path,
    ks_dir: &Path,
) -> Result<Outcome> {
    let info = inspect_apk(apk_path)?;
    let data = fs::read(apk_path)?;
    let zf = zipw::parse(data)?;
    let user_files = collect_user_files(assets_dir)?;
    if user_files.is_empty() {
        bail!("the chosen folder is empty");
    }

    let mut warnings = vec![Warn::SignatureReplaced];
    if !info.has_assets_dir {
        warnings.push(Warn::NoAssetsDir);
        if info.has_dex {
            warnings.push(Warn::DexNoAssets);
        }
    }

    let before: std::collections::BTreeSet<String> =
        zf.entries.iter().map(|e| e.name.clone()).collect();
    let asm = assemble(&zf, &user_files, "assets/")?;
    let replaced = before
        .intersection(
            &user_files
                .keys()
                .map(|r| format!("assets/{r}"))
                .collect(),
        )
        .count();
    let added = user_files.len() - replaced;
    warnings.push(Warn::Replaced(replaced));
    warnings.push(Warn::Added(added));

    let stem = apk_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "app".into());
    let out_path = out_dir.join(format!("{stem}-resigned.apk"));
    let (total, fp) = sign_and_write(asm, &out_path, ks_dir)?;
    Ok(Outcome {
        output_path: out_path,
        warnings,
        entries_total: total,
        cert_fingerprint: fp,
    })
}

/// Mode 2: wrap loose HTML/JSON files into a complete signed APK using the
/// bundled WebView template.
pub fn build_wrap(
    template_apk: &[u8],
    assets_dir: &Path,
    out_dir: &Path,
    ks_dir: &Path,
) -> Result<Outcome> {
    let user_files = collect_user_files(assets_dir)?;
    if user_files.is_empty() {
        bail!("the chosen folder is empty");
    }
    let zf = zipw::parse(template_apk.to_vec())?;

    let mut warnings = Vec::new();
    let has_index = user_files
        .keys()
        .any(|k| k.eq_ignore_ascii_case("index.html"));
    if !has_index {
        warnings.push(Warn::NoIndexHtml);
    }

    let added = user_files.len();
    let asm = assemble(&zf, &user_files, "assets/www/")?;
    warnings.push(Warn::Added(added));

    let folder_name = assets_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "app".into());
    let out_path = out_dir.join(format!("{folder_name}-signed.apk"));
    let (total, fp) = sign_and_write(asm, &out_path, ks_dir)?;
    Ok(Outcome {
        output_path: out_path,
        warnings,
        entries_total: total,
        cert_fingerprint: fp,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_template() -> Vec<u8> {
        zipw::write(vec![
            OutEntry {
                name: "AndroidManifest.xml".into(),
                source: Source::Bytes(b"fake-binary-manifest".to_vec()),
                force_stored: false,
            },
            OutEntry {
                name: "resources.arsc".into(),
                source: Source::Bytes(vec![7u8; 17]),
                force_stored: true,
            },
            OutEntry {
                name: "classes.dex".into(),
                source: Source::Bytes(vec![3u8; 5000]),
                force_stored: false,
            },
        ])
        .unwrap()
    }

    /// Full wrap pipeline; if apksigner is available (CI runners), verify the
    /// result for real.
    #[test]
    fn wrap_signs_valid_apk() {
        let base = std::env::temp_dir().join(format!("apkcore-wrap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src = base.join("src");
        let out = base.join("out");
        let ks = base.join("ks");
        fs::create_dir_all(src.join("js")).unwrap();
        fs::write(src.join("index.html"), b"<html><script src=\"js/a.js\"></script></html>").unwrap();
        fs::write(src.join("js").join("a.js"), b"console.log(1)").unwrap();
        fs::write(src.join("data.json"), b"{\"a\":1}").unwrap();

        // Prefer the real CI-built template when it exists; otherwise a tiny
        // fake one (which is why apksigner gets --min-sdk-version: it cannot
        // parse the fake manifest, and the signature check is what matters).
        let real = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..").join("resources").join("template.apk");
        let template = fs::read(&real).unwrap_or_else(|_| tiny_template());
        let outcome = build_wrap(&template, &src, &out, &ks).unwrap();
        assert!(outcome.output_path.exists());

        // read back: entries intact
        let data = fs::read(&outcome.output_path).unwrap();
        let zf = zipw::parse(data).unwrap();
        let names: Vec<&str> = zf.entries.iter().map(|e| e.name.as_str()).collect();
        for want in [
            "AndroidManifest.xml",
            "resources.arsc",
            "classes.dex",
            "assets/www/index.html",
            "assets/www/js/a.js",
            "assets/www/data.json",
            "META-INF/MANIFEST.MF",
            "META-INF/CERT.SF",
            "META-INF/CERT.EC",
        ] {
            assert!(names.contains(&want), "missing {want}");
        }

        // verify with apksigner when present (GitHub windows runners)
        if let Some(apksigner) = find_apksigner() {
            let status = std::process::Command::new(&apksigner)
                .args(["verify", "--verbose", "--min-sdk-version", "24"])
                .arg(&outcome.output_path)
                .status()
                .unwrap();
            assert!(status.success(), "apksigner verify failed");
        }

        // cryptographic check of the PKCS#7 block with openssl when present
        if let Ok(odata) = fs::read(&outcome.output_path) {
            let ozf = zipw::parse(odata).unwrap();
            let get = |n: &str| {
                let e = ozf.entries.iter().find(|e| e.name == n).unwrap();
                ozf.uncompressed(e).unwrap()
            };
            let sf = base.join("CERT.SF");
            let ec = base.join("CERT.EC");
            fs::write(&sf, get("META-INF/CERT.SF")).unwrap();
            fs::write(&ec, get("META-INF/CERT.EC")).unwrap();
            let oout = base.join("openssl.out");
            if let Ok(out) = std::process::Command::new("openssl")
                .args([
                    "cms", "-verify", "-inform", "DER", "-in",
                ])
                .arg(&ec)
                .arg("-content")
                .arg(&sf)
                .arg("-noverify")
                .arg("-out")
                .arg(&oout)
                .output()
            {
                assert!(
                    out.status.success(),
                    "openssl cms -verify failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
        }
        let _ = fs::remove_dir_all(&base);
    }

    fn find_apksigner() -> Option<PathBuf> {
        let home = std::env::var("ANDROID_HOME")
            .or_else(|_| std::env::var("ANDROID_SDK_ROOT"))
            .ok()?;
        let bt = PathBuf::from(home).join("build-tools");
        let mut dirs: Vec<PathBuf> = fs::read_dir(bt).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        dirs.sort();
        dirs.reverse();
        for d in dirs {
            for cand in ["apksigner.bat", "apksigner"] {
                let p = d.join(cand);
                if p.exists() {
                    return Some(p);
                }
            }
        }
        None
    }
}

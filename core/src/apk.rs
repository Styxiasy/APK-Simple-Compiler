//! Building signed APKs: swap assets inside an existing APK, or wrap loose
//! HTML/JSON files into a complete APK using a prebuilt WebView template.
//!
//! Both modes can also change the app's name (the manifest label) and its
//! launcher icon, and both say plainly when a particular APK cannot be
//! changed that way instead of producing a file that looks fine and is not.
//!
//! بناء ملفات APK موقَّعة: استبدال الأصول داخل ملف APK موجود، أو تحويل ملفات
//! HTML و JSON إلى ملف APK كامل باستخدام قالب WebView مُضمَّن في البرنامج.
//! ويستطيع الوضعان تغيير اسم التطبيق وأيقونته، مع توضيح الحدود عند تعذُّر ذلك.

use crate::apkmeta;
use crate::signer;
use crate::zipw::{self, OutEntry, Source, ZipFile};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum Warn {
    NoAssetsDir,
    DexNoAssets,
    SignatureReplaced,
    Replaced(usize),
    Added(usize),
    NoIndexHtml,
    /// The label was rewritten in the binary manifest.
    LabelChanged(String),
    /// This APK has no application label attribute to rewrite.
    LabelUnsupported,
    /// Launcher icons were replaced (count).
    IconChanged(usize),
    /// No plain-PNG launcher icons at standard paths; nothing replaced.
    IconUnsupported,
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

/// What the user asked to change about the app's identity.
#[derive(Default, Clone)]
pub struct Identity<'a> {
    pub label: Option<&'a str>,
    pub icon_png: Option<&'a [u8]>,
}

pub fn inspect_apk(path: &Path) -> Result<ApkInfo> {
    let data = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let zf = zipw::parse(data)?;
    let mut info = ApkInfo {
        entries: zf.entries.len(),
        size_bytes: fs::metadata(path)?.len(),
        has_assets_dir: false,
        has_dex: false,
        has_native_libs: false,
    };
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

fn collect_user_files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).with_context(|| format!("read dir {}", d.display()))? {
            let entry = entry?;
            let ft = entry.file_type()?;
            let p = entry.path();
            // Real folders and files only. Symbolic links and other reparse
            // points are skipped, so a link inside the chosen folder cannot
            // pull files from elsewhere into the APK or loop forever.
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() {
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

/// PNG pixel size from the IHDR chunk, without decoding the image.
fn png_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    Some((w, h))
}

/// Decode the user's image and encode it at exactly the size the APK's own
/// icon file uses, so densities and resources.arsc stay untouched.
fn resize_icon(src: &image::DynamicImage, w: u32, h: u32) -> Result<Vec<u8>> {
    let rgba = src.to_rgba8();
    let scaled = image::imageops::resize(&rgba, w, h, image::imageops::FilterType::Lanczos3);
    let mut out = Vec::new();
    scaled
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .context("encode icon png")?;
    Ok(out)
}

struct Assembly {
    out_entries: Vec<OutEntry>,
    digest_list: Vec<(String, [u8; 32])>,
}

fn assemble(
    zf: &ZipFile,
    user_files: &BTreeMap<String, Vec<u8>>,
    target_prefix: &str,
    identity: &Identity,
    warnings: &mut Vec<Warn>,
) -> Result<Assembly> {
    let mut out_entries: Vec<OutEntry> = Vec::new();
    let mut digest_list: Vec<(String, [u8; 32])> = Vec::new();
    let mut remaining: BTreeMap<String, Vec<u8>> = user_files
        .iter()
        .map(|(rel, bytes)| (format!("{target_prefix}{rel}"), bytes.clone()))
        .collect();

    let icon_source: Option<image::DynamicImage> = match identity.icon_png {
        Some(bytes) => Some(image::load_from_memory(bytes).context("decode the chosen icon")?),
        None => None,
    };
    let mut icons_replaced = 0usize;
    let mut icon_names: Vec<String> = Vec::new();

    for e in &zf.entries {
        if is_signature_file(&e.name) {
            continue;
        }
        if let Some(bytes) = remaining.remove(&e.name) {
            digest_list.push((e.name.clone(), sha256(&bytes)));
            out_entries.push(OutEntry {
                name: e.name.clone(),
                source: Source::Bytes(bytes),
                force_stored: e.name.ends_with(".arsc"),
            });
            continue;
        }

        let plain = zf.uncompressed(e)?;
        let mut replaced_bytes: Option<Vec<u8>> = None;

        // App label lives in the binary manifest.
        if e.name == "AndroidManifest.xml" {
            if let Some(label) = identity.label {
                match apkmeta::patch_label(&plain, label) {
                    Ok(Some(patched)) => {
                        replaced_bytes = Some(patched);
                        warnings.push(Warn::LabelChanged(label.to_string()));
                    }
                    Ok(None) => warnings.push(Warn::LabelUnsupported),
                    Err(err) => {
                        warnings.push(Warn::LabelUnsupported);
                        let _ = err;
                    }
                }
            }
        }

        // Launcher icons: only plain PNGs at conventional paths, replaced at
        // their existing pixel size.
        if replaced_bytes.is_none() {
            if let Some(src) = &icon_source {
                if apkmeta::launcher_icons(zf).iter().any(|n| n == &e.name) {
                    if let Some((w, h)) = png_dims(&plain) {
                        match resize_icon(src, w, h) {
                            Ok(png) => {
                                replaced_bytes = Some(png);
                                icons_replaced += 1;
                                icon_names.push(e.name.clone());
                            }
                            Err(_) => {}
                        }
                    }
                }
            }
        }

        match replaced_bytes {
            Some(bytes) => {
                digest_list.push((e.name.clone(), sha256(&bytes)));
                out_entries.push(OutEntry {
                    name: e.name.clone(),
                    source: Source::Bytes(bytes),
                    force_stored: false,
                });
            }
            None => {
                let raw = zf.raw_compressed(e)?;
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
    }

    if identity.icon_png.is_some() {
        if icons_replaced > 0 {
            warnings.push(Warn::IconChanged(icons_replaced));
        } else {
            warnings.push(Warn::IconUnsupported);
        }
    }

    for (name, bytes) in remaining {
        digest_list.push((name.clone(), sha256(&bytes)));
        out_entries.push(OutEntry {
            name,
            source: Source::Bytes(bytes),
            force_stored: false,
        });
    }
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
    identity: &Identity,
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

    let asm = assemble(&zf, &user_files, "assets/", identity, &mut warnings)?;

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
    identity: &Identity,
) -> Result<Outcome> {
    let user_files = collect_user_files(assets_dir)?;
    if user_files.is_empty() {
        bail!("the chosen folder is empty");
    }
    let zf = zipw::parse(template_apk.to_vec())?;

    let mut warnings = Vec::new();
    if !user_files
        .keys()
        .any(|k| k.eq_ignore_ascii_case("index.html"))
    {
        warnings.push(Warn::NoIndexHtml);
    }
    warnings.push(Warn::Added(user_files.len()));

    let asm = assemble(&zf, &user_files, "assets/www/", identity, &mut warnings)?;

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

    #[cfg(unix)]
    #[test]
    fn collect_skips_symlinks() {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("apkcore-links-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let outside = base.join("outside.txt");
        let src = base.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(&outside, b"not for the APK").unwrap();
        fs::write(src.join("index.html"), b"<html></html>").unwrap();
        symlink(&outside, src.join("leak.txt")).unwrap();
        symlink(&base, src.join("loop")).unwrap();

        let files = collect_user_files(&src).unwrap();
        assert!(files.contains_key("index.html"));
        assert!(!files.contains_key("leak.txt"));
        assert!(!files.keys().any(|k| k.starts_with("loop/")));
        let _ = fs::remove_dir_all(&base);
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

        let real = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..").join("resources").join("template.apk");
        let template = fs::read(&real).unwrap_or_else(|_| tiny_template());
        let outcome = build_wrap(&template, &src, &out, &ks, &Identity::default()).unwrap();
        assert!(outcome.output_path.exists());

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

        if let Some(apksigner) = find_apksigner() {
            let status = std::process::Command::new(&apksigner)
                .args(["verify", "--verbose", "--min-sdk-version", "24"])
                .arg(&outcome.output_path)
                .status()
                .unwrap();
            assert!(status.success(), "apksigner verify failed");
        }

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
                .args(["cms", "-verify", "-inform", "DER", "-in"])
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

    /// The CI-built template is a real APK: read its metadata, change its
    /// label, and confirm the result still verifies with apksigner.
    #[test]
    fn template_metadata_and_label() {
        let real = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..").join("resources").join("template.apk");
        let Ok(bytes) = fs::read(&real) else {
            return; // local run without the SDK-built template
        };
        let size = bytes.len() as u64;
        let zf = zipw::parse(bytes).unwrap();
        let meta = apkmeta::read(&zf, size).unwrap();
        assert_eq!(meta.package.as_deref(), Some("com.apksimple.webapp"));
        assert_eq!(meta.min_sdk, Some(24));
        assert_eq!(meta.target_sdk, Some(34));
        assert!(meta.permissions.iter().any(|p| p.ends_with("INTERNET")));
        assert!(meta.is_webview);
        assert!(meta.label_patchable, "template must carry an application label");
        assert!(!meta.icon_entries.is_empty(), "template must ship launcher icons");

        let manifest = apkmeta::manifest_bytes(&zf).unwrap();
        let patched = apkmeta::patch_label(&manifest, "My App").unwrap().unwrap();
        let doc = crate::axml::Axml::parse(&patched).unwrap();
        let app = doc.element("application").unwrap().clone();
        assert_eq!(
            doc.string_attr(&app, crate::axml::ATTR_LABEL, "label").as_deref(),
            Some("My App")
        );
    }

    fn find_apksigner() -> Option<PathBuf> {
        let home = std::env::var("ANDROID_HOME")
            .or_else(|_| std::env::var("ANDROID_SDK_ROOT"))
            .ok()?;
        let bt = PathBuf::from(home).join("build-tools");
        let mut dirs: Vec<PathBuf> = fs::read_dir(bt)
            .ok()?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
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

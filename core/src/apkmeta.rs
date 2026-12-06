//! Reading what an APK says about itself: package, versions, SDK levels,
//! permissions, app label, and whether it looks like a WebView app.
//!
//! Everything here comes from the APK's own binary `AndroidManifest.xml`, so
//! the panel in the app reports facts, not guesses. A field stored as a
//! reference into `resources.arsc` is reported as a reference rather than
//! resolved to a number we did not actually read.
//!
//! قراءة بيانات ملف APK من الـAndroidManifest.xml الثنائي: اسم الحزمة،
//! والإصدارات، ومستويات SDK، والصلاحيات، واسم التطبيق، وما إذا كان تطبيق WebView.

use crate::axml::{self, Axml, Value};
use crate::zipw::{self, ZipFile};
use anyhow::{Context, Result};

#[derive(Debug, Clone, Default)]
pub struct ApkMeta {
    pub package: Option<String>,
    pub version_name: Option<String>,
    pub version_code: Option<i64>,
    pub min_sdk: Option<i64>,
    pub target_sdk: Option<i64>,
    pub permissions: Vec<String>,
    pub label: Option<String>,
    /// The label is a resource reference we did not resolve.
    pub label_is_reference: bool,
    /// True when <application android:label> exists and can be rewritten.
    pub label_patchable: bool,
    pub is_webview: bool,
    pub entries: usize,
    pub size_bytes: u64,
    pub has_assets: bool,
    pub has_dex: bool,
    /// Launcher icon files that are plain PNGs at standard paths.
    pub icon_entries: Vec<String>,
}

pub fn manifest_bytes(zf: &ZipFile) -> Result<Vec<u8>> {
    let entry = zf
        .entries
        .iter()
        .find(|e| e.name == "AndroidManifest.xml")
        .context("APK has no AndroidManifest.xml")?;
    zf.uncompressed(entry)
}

pub fn read(zf: &ZipFile, size_bytes: u64) -> Result<ApkMeta> {
    let raw = manifest_bytes(zf)?;
    let doc = Axml::parse(&raw).context("parse AndroidManifest.xml")?;
    let mut meta = ApkMeta {
        entries: zf.entries.len(),
        size_bytes,
        ..Default::default()
    };

    if let Some(m) = doc.element("manifest") {
        meta.package = doc.string_attr(m, 0, "package");
        meta.version_name = doc.string_attr(m, axml::ATTR_VERSION_NAME, "versionName");
        meta.version_code = doc.int_attr(m, axml::ATTR_VERSION_CODE, "versionCode");
    }
    if let Some(sdk) = doc.element("uses-sdk") {
        meta.min_sdk = doc.int_attr(sdk, axml::ATTR_MIN_SDK, "minSdkVersion");
        meta.target_sdk = doc.int_attr(sdk, axml::ATTR_TARGET_SDK, "targetSdkVersion");
    }
    for el in doc.elements.iter().filter(|e| e.name == "uses-permission") {
        if let Some(name) = doc.string_attr(el, axml::ATTR_NAME, "name") {
            meta.permissions.push(name);
        }
    }
    if let Some(app) = doc.element("application") {
        if let Some(a) = doc.attr(app, axml::ATTR_LABEL, "label") {
            match doc.value(a) {
                Value::Str(s) => meta.label = Some(s),
                Value::Ref(_) => meta.label_is_reference = true,
                _ => {}
            }
        }
        meta.label_patchable = doc
            .attr(app, axml::ATTR_LABEL, "label")
            .is_some();
    }

    meta.has_assets = zf.entries.iter().any(|e| e.name.starts_with("assets/"));
    meta.has_dex = zf.entries.iter().any(|e| e.name.ends_with(".dex"));
    meta.icon_entries = launcher_icons(zf);

    // WebView app: a bundled html entry, or WebView classes in the dex.
    let html_asset = zf
        .entries
        .iter()
        .any(|e| e.name.starts_with("assets/") && e.name.to_ascii_lowercase().ends_with(".html"));
    let mut dex_webview = false;
    for e in zf.entries.iter().filter(|e| e.name.ends_with(".dex")) {
        if let Ok(bytes) = zf.uncompressed(e) {
            if contains(&bytes, b"Landroid/webkit/WebView;") {
                dex_webview = true;
                break;
            }
        }
    }
    meta.is_webview = html_asset || dex_webview;

    Ok(meta)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Plain-PNG launcher icons at the conventional paths. Adaptive icons and
/// icons referenced through resources.arsc are deliberately not guessed at.
pub fn launcher_icons(zf: &ZipFile) -> Vec<String> {
    const STEMS: [&str; 5] = [
        "ic_launcher",
        "ic_launcher_round",
        "app_icon",
        "icon",
        "appicon",
    ];
    zf.entries
        .iter()
        .filter(|e| {
            if !e.name.starts_with("res/") || !e.name.to_ascii_lowercase().ends_with(".png") {
                return false;
            }
            let stem = e
                .name
                .rsplit('/')
                .next()
                .unwrap_or("")
                .trim_end_matches(".png")
                .to_ascii_lowercase();
            STEMS.contains(&stem.as_str())
        })
        .map(|e| e.name.clone())
        .collect()
}

/// Rewrite the application label. Returns None when the APK has no label
/// attribute that can be changed, so callers can say so instead of pretending.
pub fn patch_label(manifest: &[u8], label: &str) -> Result<Option<Vec<u8>>> {
    let mut doc = Axml::parse(manifest).context("parse manifest for label patch")?;
    if !doc.set_application_label(label)? {
        return Ok(None);
    }
    let out = doc.to_bytes()?;
    // Read the result back before trusting it.
    let check = Axml::parse(&out).context("re-parse patched manifest")?;
    let app = check
        .element("application")
        .context("patched manifest lost <application>")?
        .clone();
    let got = check.string_attr(&app, axml::ATTR_LABEL, "label");
    if got.as_deref() != Some(label) {
        anyhow::bail!("label patch did not read back as expected");
    }
    Ok(Some(out))
}

/// Convenience for callers holding a whole APK rather than a parsed one.
pub fn read_path(path: &std::path::Path) -> Result<ApkMeta> {
    let data = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let size = data.len() as u64;
    let zf = zipw::parse(data)?;
    read(&zf, size)
}

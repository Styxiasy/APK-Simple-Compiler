//! APK Simple Compiler - native Rust GUI (iced, no webview).
//!
//! One screen, Arabic, two modes:
//!   1. Wrap:  a folder of HTML/JSON/etc -> complete signed APK (WebView app).
//!   2. Swap:  an existing APK + a folder -> same APK with those files inside
//!             assets/ replaced or added, re-signed so it installs.
//!
//! Signing is silent: the app keeps one self-managed key under
//! %APPDATA%\APKSimpleCompiler\keys and signs every APK with it.
//!
//! مُجمِّع APK البسيط: واجهة رسومية أصلية بلغة Rust (مكتبة iced، دون webview).
//! شاشة واحدة بوضعين:
//!   1. الإنشاء: مجلد من ملفات HTML و JSON وغيرها -> ملف APK كامل وموقَّع.
//!   2. التعديل: ملف APK موجود + مجلد -> الملف نفسه بعد استبدال أو إضافة
//!      محتويات assets/ وإعادة التوقيع.
//! التوقيع تلقائي: يحتفظ البرنامج بمفتاح واحد يديره بنفسه في المسار
//! %APPDATA%\APKSimpleCompiler\keys ويوقّع به كل ملف APK.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::widget::{button, column, container, radio, row, scrollable, text, Space};
use iced::{Element, Length, Size, Task, Theme};
use std::path::PathBuf;

static TEMPLATE_APK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/template.apk"));

fn main() -> iced::Result {
    iced::application("مُجمِّع APK البسيط", App::update, App::view)
        .theme(|_| Theme::Dark)
        .window(iced::window::Settings {
            size: Size::new(880.0, 720.0),
            min_size: Some(Size::new(640.0, 560.0)),
            ..Default::default()
        })
        .run_with(App::init)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Wrap,
    Swap,
}

#[derive(Debug, Clone)]
struct EnvRow {
    name: &'static str,
    found: bool,
    detail: String,
}

#[derive(Debug, Clone)]
struct BuildReport {
    output: PathBuf,
    log: Vec<String>,
}

#[derive(Debug, Clone)]
enum Msg {
    ModeSelected(Mode),
    PickApk,
    PickedApk(Option<PathBuf>),
    PickAssets,
    PickedAssets(Option<PathBuf>),
    PickOut,
    PickedOut(Option<PathBuf>),
    EnvLoaded(Vec<EnvRow>),
    Build,
    BuildDone(Result<BuildReport, String>),
    OpenOutput(PathBuf),
}

struct App {
    mode: Mode,
    apk_path: Option<PathBuf>,
    apk_info: Option<String>,
    assets_dir: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    env_rows: Vec<EnvRow>,
    log: Vec<String>,
    busy: bool,
}

impl Default for App {
    fn default() -> Self {
        let out_dir = std::env::var("USERPROFILE")
            .ok()
            .map(|p| PathBuf::from(p).join("Desktop").join("APK"))
            .filter(|p| p.parent().map(|d| d.exists()).unwrap_or(false));
        Self {
            mode: Mode::Wrap,
            apk_path: None,
            apk_info: None,
            assets_dir: None,
            out_dir,
            env_rows: Vec::new(),
            log: vec!["أهلًا. اختار الوضع، اختار الملفات، ودوس زرار البناء.".into()],
            busy: false,
        }
    }
}

fn keystore_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("APKSimpleCompiler").join("keys")
}

impl App {
    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::ModeSelected(m) => self.mode = m,
            Msg::PickApk => {
                return Task::perform(
                    async {
                        rfd::FileDialog::new()
                            .add_filter("APK", &["apk"])
                            .pick_file()
                    },
                    Msg::PickedApk,
                );
            }
            Msg::PickedApk(p) => {
                self.apk_info = None;
                if let Some(path) = &p {
                    match apkcore::apk::inspect_apk(path) {
                        Ok(info) => {
                            let mut parts = vec![format!(
                                "{} مدخل، {:.1} ميجا",
                                info.entries,
                                info.size_bytes as f64 / 1_048_576.0
                            )];
                            parts.push(if info.has_assets_dir {
                                "فيه مجلد assets".into()
                            } else {
                                "مفيهوش مجلد assets".into()
                            });
                            if !info.has_assets_dir && info.has_dex {
                                parts.push("تعديله محتاج تفكيك كود حقيقي - خارج نطاق الأداة".into());
                            }
                            self.apk_info = Some(parts.join(" - "));
                        }
                        Err(e) => self.apk_info = Some(format!("تعذّر فحص الملف: {e}")),
                    }
                }
                self.apk_path = p;
            }
            Msg::PickAssets => {
                return Task::perform(async { rfd::FileDialog::new().pick_folder() }, Msg::PickedAssets);
            }
            Msg::PickedAssets(p) => self.assets_dir = p,
            Msg::PickOut => {
                return Task::perform(async { rfd::FileDialog::new().pick_folder() }, Msg::PickedOut);
            }
            Msg::PickedOut(p) => {
                if p.is_some() {
                    self.out_dir = p;
                }
            }
            Msg::EnvLoaded(rows) => self.env_rows = rows,
            Msg::Build => {
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                self.log.clear();
                self.log.push("جاري البناء...".into());
                let (mode, apk, assets, out) = (
                    self.mode,
                    self.apk_path.clone(),
                    self.assets_dir.clone(),
                    self.out_dir.clone(),
                );
                return Task::perform(
                    async move { run_build(mode, apk, assets, out) },
                    Msg::BuildDone,
                );
            }
            Msg::BuildDone(Ok(report)) => {
                self.busy = false;
                self.log = report.log;
                self.log.push(String::new());
                self.log.push("تم. الملف الجاهز:".into());
                self.log.push(report.output.display().to_string());
            }
            Msg::BuildDone(Err(e)) => {
                self.busy = false;
                self.log.push(format!("فشل البناء: {e}"));
            }
            Msg::OpenOutput(path) => {
                open_in_explorer(&path);
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Msg> {
        let title = text("مُجمِّع APK البسيط").size(30);
        let subtitle = text("حوّل ملفات HTML و JSON إلى ملف APK كامل ومُوقَّع يتثبّت على طول")
            .size(14);

        let mode_row = row![
            radio(
                "APK جديد من ملفاتي",
                Mode::Wrap,
                Some(self.mode),
                Msg::ModeSelected
            ),
            radio(
                "تعديل APK موجود",
                Mode::Swap,
                Some(self.mode),
                Msg::ModeSelected
            ),
        ]
        .spacing(24);

        let panel: Element<Msg> = match self.mode {
            Mode::Wrap => self.wrap_panel(),
            Mode::Swap => self.swap_panel(),
        };

        let env_card = self.env_card();

        let ready = self.assets_dir.is_some()
            && self.out_dir.is_some()
            && (self.mode == Mode::Wrap || self.apk_path.is_some())
            && !self.busy
            && (self.mode == Mode::Swap || !TEMPLATE_APK.is_empty());

        let mut build_btn = button(text("ابنِ الـ APK").size(18))
            .padding([12, 40]);
        if ready {
            build_btn = build_btn.on_press(Msg::Build);
        }

        // Log, newest line on top.
        let mut log_col = column![].spacing(4);
        for line in self.log.iter().rev() {
            log_col = log_col.push(text(line.clone()).size(13));
        }
        let log_view = container(scrollable(log_col))
            .height(Length::Fixed(200.0))
            .width(Length::Fill)
            .padding(10)
            .style(container::bordered_box);

        let mut open_btn = button(text("افتح مكان الملف"));
        if let Some(path) = self
            .log
            .iter()
            .find(|l| l.ends_with(".apk"))
            .map(PathBuf::from)
        {
            open_btn = open_btn.on_press(Msg::OpenOutput(path));
        }

        let content = column![
            title,
            subtitle,
            Space::with_height(10),
            mode_row,
            Space::with_height(6),
            panel,
            env_card,
            row![build_btn, Space::with_width(16), open_btn],
            log_view,
        ]
        .spacing(12)
        .padding(24)
        .width(Length::Fill);

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn wrap_panel(&self) -> Element<'_, Msg> {
        let picked_assets = self
            .assets_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "لسه مختارش مجلد".into());
        let picked_out = self
            .out_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "لسه مختارش مكان".into());

        column![
            text("مجلد فيه ملفاتك (لازم index.html يكون فيه). هتتحط جوه التطبيق زي ما هي.").size(14),
            row![
                button(text("اختار مجلد الملفات")).on_press(Msg::PickAssets),
                text(picked_assets).size(13),
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
            row![
                button(text("اختار مكان الحفظ")).on_press(Msg::PickOut),
                text(picked_out).size(13),
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
            text("ملحوظة: اسم التطبيق على الموبايل ثابت في النسخة دي (WebApp)، والتطبيق بيفتح index.html على طول.")
                .size(12),
        ]
        .spacing(10)
        .into()
    }

    fn swap_panel(&self) -> Element<'_, Msg> {
        let picked_apk = self
            .apk_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "لسه مختارش APK".into());
        let picked_assets = self
            .assets_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "لسه مختارش مجلد".into());
        let picked_out = self
            .out_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "لسه مختارش مكان".into());
        let info = self.apk_info.clone().unwrap_or_default();

        column![
            text("APK موجود عندك + مجلد ملفاتك. الملفات هتتبدل أو تتضاف جوه assets/ وتتوقّع من جديد.").size(14),
            row![
                button(text("اختار ملف APK")).on_press(Msg::PickApk),
                text(picked_apk).size(13),
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
            text(info).size(12),
            row![
                button(text("اختار مجلد الملفات")).on_press(Msg::PickAssets),
                text(picked_assets).size(13),
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
            row![
                button(text("اختار مكان الحفظ")).on_press(Msg::PickOut),
                text(picked_out).size(13),
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
            text("تنبيه: التوقيع الأصلي بيتبدل، فلو التطبيق متثبت عندك بالفعل لازم تشيله الأول.")
                .size(12),
        ]
        .spacing(10)
        .into()
    }

    fn env_card(&self) -> Element<'_, Msg> {
        let mut col = column![
            text("فحص البيئة (اختياري - البرنامج شغال بالكامل من غير جافا ولا أندرويد SDK):").size(13)
        ]
        .spacing(4);
        for r in &self.env_rows {
            let mark = if r.found { "موجود ✓" } else { "مش موجود ✗" };
            col = col.push(
                text(format!("{}: {} {}", r.name, mark, r.detail)).size(12),
            );
        }
        container(col)
            .width(Length::Fill)
            .padding(10)
            .style(container::bordered_box)
            .into()
    }
}

fn run_build(
    mode: Mode,
    apk: Option<PathBuf>,
    assets: Option<PathBuf>,
    out: Option<PathBuf>,
) -> Result<BuildReport, String> {
    let assets = assets.ok_or("اختار مجلد الملفات الأول")?;
    let out = out.ok_or("اختار مكان الحفظ الأول")?;
    let ks = keystore_dir();
    let mut log: Vec<String> = Vec::new();

    let outcome = match mode {
        Mode::Wrap => {
            if TEMPLATE_APK.is_empty() {
                return Err("النسخة دي اتبنت من غير قالب WebView - نزّل النسخة الرسمية من صفحة Releases".into());
            }
            log.push("بنية APK جديد من ملفاتك...".into());
            apkcore::apk::build_wrap(TEMPLATE_APK, &assets, &out, &ks).map_err(|e| e.to_string())?
        }
        Mode::Swap => {
            let apk = apk.ok_or("اختار ملف APK الأول")?;
            log.push("بفتح الـAPK وبدّل الملفات...".into());
            apkcore::apk::build_swap(&apk, &assets, &out, &ks).map_err(|e| e.to_string())?
        }
    };

    for w in &outcome.warnings {
        use apkcore::apk::Warn::*;
        let line = match w {
            SignatureReplaced => "التوقيع الأصلي اتبدل بتوقيع البرنامج.".into(),
            NoAssetsDir => "الـAPK ده مفيهوش مجلد assets - الملفات اتضافت لكن غالبًا التطبيق مش هيقرأها.".into(),
            DexNoAssets => "ده تطبيق كود فقط؛ تعديله الصح محتاج تفكيك smali/dex، وده خارج نطاق الأداة دي.".into(),
            Replaced(n) => format!("اتبدل {n} ملف جوه الـAPK."),
            Added(n) => format!("اتضاف {n} ملف جديد."),
            NoIndexHtml => "مفيش index.html في المجلد - التطبيق هيفتح على صفحة فاضية. ضيف index.html وأعد البناء.".into(),
        };
        log.push(line);
    }
    log.push(format!("عدد المداخل في الملف النهائي: {}", outcome.entries_total));
    log.push(format!("بصمة الشهادة (SHA-256): {}", outcome.cert_fingerprint));
    log.push("اتوقّع بنجاح.".into());

    Ok(BuildReport {
        output: outcome.output_path,
        log,
    })
}

#[cfg(windows)]
fn open_in_explorer(path: &std::path::Path) {
    let arg = format!("/select,{}", path.display());
    let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
}

#[cfg(not(windows))]
fn open_in_explorer(_path: &std::path::Path) {}

#[cfg(windows)]
fn where_ok(exe: &str) -> Option<String> {
    let out = std::process::Command::new("where.exe").arg(exe).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let first = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if first.is_empty() {
        None
    } else {
        Some(first)
    }
}

#[cfg(not(windows))]
fn where_ok(exe: &str) -> Option<String> {
    let out = std::process::Command::new("which").arg(exe).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let first = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if first.is_empty() {
        None
    } else {
        Some(first)
    }
}

fn sdk_tool(tool_exe: &str, tool_bat: &str) -> Option<String> {
    let home = std::env::var("ANDROID_HOME")
        .or_else(|_| std::env::var("ANDROID_SDK_ROOT"))
        .ok()?;
    let bt = PathBuf::from(home).join("build-tools");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(bt)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs.reverse();
    for d in dirs {
        for cand in [tool_exe, tool_bat] {
            let p = d.join(cand);
            if p.exists() {
                return Some(p.display().to_string());
            }
        }
    }
    None
}

fn check_env() -> Vec<EnvRow> {
    let mut rows = Vec::new();
    let java = where_ok("java");
    rows.push(EnvRow {
        name: "Java",
        found: java.is_some(),
        detail: java.unwrap_or_default(),
    });
    let apksigner = where_ok("apksigner").or_else(|| sdk_tool("apksigner", "apksigner.bat"));
    rows.push(EnvRow {
        name: "apksigner",
        found: apksigner.is_some(),
        detail: apksigner.unwrap_or_default(),
    });
    let zipalign = where_ok("zipalign").or_else(|| sdk_tool("zipalign.exe", "zipalign"));
    rows.push(EnvRow {
        name: "zipalign",
        found: zipalign.is_some(),
        detail: zipalign.unwrap_or_default(),
    });
    let aapt2 = where_ok("aapt2").or_else(|| sdk_tool("aapt2.exe", "aapt2"));
    rows.push(EnvRow {
        name: "aapt2",
        found: aapt2.is_some(),
        detail: aapt2.unwrap_or_default(),
    });
    rows
}

impl App {
    fn init() -> (Self, Task<Msg>) {
        let app = App::default();
        let task = Task::perform(async { check_env() }, Msg::EnvLoaded);
        (app, task)
    }
}

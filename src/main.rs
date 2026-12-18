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
//! شاشة واحدة بوضعين: إنشاء APK جديد من ملفات المستخدم، أو تعديل ملف APK موجود
//! بإعادة التوقيع. والتوقيع تلقائي بمفتاح واحد يديره البرنامج بنفسه.

#![cfg_attr(
    all(not(debug_assertions), not(feature = "console")),
    windows_subsystem = "windows"
)]

mod diag;

use iced::widget::{
    button, column, container, radio, row, scrollable, text, text_input, Space,
};
use iced::{Element, Length, Size, Task, Theme};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

static TEMPLATE_APK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/template.apk"));

fn main() {
    // First statement in the program: open startup.log and log every step.
    diag::init();

    if diag::wants_diag() {
        diag::write_report();
        return;
    }

    diag::step("creating the iced runtime and the main window");

    let result = iced::application("مُجمِّع APK البسيط", App::update, App::view)
        .subscription(App::subscription)
        .theme(|_| Theme::Dark)
        .window(iced::window::Settings {
            size: Size::new(900.0, 720.0),
            min_size: Some(Size::new(680.0, 540.0)),
            ..Default::default()
        })
        .run_with(App::init);

    match result {
        Ok(()) => diag::step("window closed, exiting normally"),
        Err(e) => diag::fatal(&format!("the window could not be created: {e}")),
    }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Recent {
    mode: String,
    apk: Option<String>,
    assets: Option<String>,
    out: Option<String>,
    label: Option<String>,
    at: u64,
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
    PickIcon,
    PickedIcon(Option<PathBuf>),
    ClearIcon,
    LabelChanged(String),
    UseApkLabel,
    Dropped(PathBuf),
    Hover(bool),
    EnvLoaded(Vec<EnvRow>),
    RecentsLoaded(Vec<Recent>),
    OpenRecent(usize),
    Preview,
    Build,
    BuildDone(Result<BuildReport, String>),
    Install,
    InstallDone(String),
    OpenOutput(PathBuf),
}

struct App {
    mode: Mode,
    apk_path: Option<PathBuf>,
    apk_meta: Option<apkcore::apkmeta::ApkMeta>,
    apk_summary: String,
    assets_dir: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    icon_path: Option<PathBuf>,
    label: String,
    label_touched: bool,
    env_rows: Vec<EnvRow>,
    adb: Option<String>,
    recents: Vec<Recent>,
    log: Vec<String>,
    busy: bool,
    hovering: bool,
    last_output: Option<PathBuf>,
}

fn app_data_dir() -> PathBuf {
    std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("APKSimpleCompiler")
}

fn keystore_dir() -> PathBuf {
    app_data_dir().join("keys")
}

fn recents_path() -> PathBuf {
    app_data_dir().join("recent.json")
}

fn load_recents() -> Vec<Recent> {
    std::fs::read_to_string(recents_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<Recent>>(&s).ok())
        .unwrap_or_default()
}

fn save_recents(list: &[Recent]) {
    let dir = app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(s) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(recents_path(), s);
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn find_adb() -> Option<String> {
    if let Some(p) = where_ok("adb") {
        return Some(p);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(home) = std::env::var("ANDROID_HOME") {
        candidates.push(PathBuf::from(home).join("platform-tools").join("adb.exe"));
    }
    if let Ok(home) = std::env::var("ANDROID_SDK_ROOT") {
        candidates.push(PathBuf::from(home).join("platform-tools").join("adb.exe"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("Android")
                .join("Sdk")
                .join("platform-tools")
                .join("adb.exe"),
        );
    }
    candidates
        .into_iter()
        .find(|p| p.exists())
        .map(|p| p.display().to_string())
}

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
    let adb = find_adb();
    rows.push(EnvRow {
        name: "adb",
        found: adb.is_some(),
        detail: adb.unwrap_or_else(|| "مش مثبت (لازم للتثبيت على الموبايل)".into()),
    });
    rows
}

impl App {
    fn init() -> (Self, Task<Msg>) {
        let app = App {
            mode: Mode::Wrap,
            apk_path: None,
            apk_meta: None,
            apk_summary: String::new(),
            assets_dir: None,
            out_dir: default_out_dir(),
            icon_path: None,
            label: String::new(),
            label_touched: false,
            env_rows: Vec::new(),
            adb: find_adb(),
            recents: Vec::new(),
            log: vec!["أهلًا. اختار الملفات أو اسحبها على الشاشة، وبعدين دوس ابنِ.".into()],
            busy: false,
            hovering: false,
            last_output: None,
        };
        let task = Task::batch([
            Task::perform(async { check_env() }, Msg::EnvLoaded),
            Task::perform(async { load_recents() }, Msg::RecentsLoaded),
        ]);
        diag::step("App::init called: the window is up, building the UI");
        (app, task)
    }

    fn subscription(&self) -> iced::Subscription<Msg> {
        iced::event::listen_with(|event, _status, _window| match event {
            iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                Some(Msg::Dropped(path))
            }
            iced::Event::Window(iced::window::Event::FileHovered(_)) => Some(Msg::Hover(true)),
            iced::Event::Window(iced::window::Event::FilesHoveredLeft) => Some(Msg::Hover(false)),
            _ => None,
        })
    }

    fn set_apk(&mut self, path: PathBuf) {
        self.apk_summary = match apkcore::apkmeta::read_path(&path) {
            Ok(meta) => {
                let mut parts = vec![format!(
                    "{} مدخل، {:.1} ميجا",
                    meta.entries,
                    meta.size_bytes as f64 / 1_048_576.0
                )];
                parts.push(if meta.has_assets {
                    "فيه مجلد assets".into()
                } else {
                    "مفيهوش مجلد assets".into()
                });
                if let Some(pkg) = &meta.package {
                    parts.push(pkg.clone());
                }
                if !meta.label_patchable {
                    parts.push("مفيش label يتغيّر".into());
                }
                self.label = meta.label.clone().unwrap_or_default();
                self.apk_meta = Some(meta);
                parts.join(" - ")
            }
            Err(e) => {
                self.apk_meta = None;
                format!("تعذّر قراءة الملف: {e}")
            }
        };
        self.apk_path = Some(path);
    }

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
                )
            }
            Msg::PickedApk(p) => {
                if let Some(path) = p {
                    self.set_apk(path);
                }
            }
            Msg::PickAssets => {
                return Task::perform(async { rfd::FileDialog::new().pick_folder() }, Msg::PickedAssets)
            }
            Msg::PickedAssets(p) => self.assets_dir = p,
            Msg::PickOut => {
                return Task::perform(async { rfd::FileDialog::new().pick_folder() }, Msg::PickedOut)
            }
            Msg::PickedOut(p) => {
                if p.is_some() {
                    self.out_dir = p;
                }
            }
            Msg::PickIcon => {
                return Task::perform(
                    async {
                        rfd::FileDialog::new()
                            .add_filter("PNG", &["png"])
                            .pick_file()
                    },
                    Msg::PickedIcon,
                )
            }
            Msg::PickedIcon(p) => self.icon_path = p,
            Msg::ClearIcon => self.icon_path = None,
            Msg::LabelChanged(s) => {
                self.label = s;
                self.label_touched = true;
            }
            Msg::UseApkLabel => {
                if let Some(meta) = &self.apk_meta {
                    self.label = meta.label.clone().unwrap_or_default();
                }
            }
            Msg::Dropped(path) => {
                if path.is_dir() {
                    self.assets_dir = Some(path);
                } else if path
                    .extension()
                    .map(|e| e.eq_ignore_ascii_case("apk"))
                    .unwrap_or(false)
                {
                    self.mode = Mode::Swap;
                    self.set_apk(path);
                } else if path
                    .extension()
                    .map(|e| e.eq_ignore_ascii_case("png"))
                    .unwrap_or(false)
                {
                    self.icon_path = Some(path);
                } else {
                    self.log
                        .push(format!("الملف ده مش مدعوم: {}", path.display()));
                }
            }
            Msg::Hover(h) => self.hovering = h,
            Msg::EnvLoaded(rows) => self.env_rows = rows,
            Msg::RecentsLoaded(list) => self.recents = list,
            Msg::OpenRecent(i) => {
                if let Some(r) = self.recents.get(i).cloned() {
                    if r.mode == "swap" {
                        self.mode = Mode::Swap;
                        if let Some(a) = r.apk {
                            let p = PathBuf::from(a);
                            if p.exists() {
                                self.set_apk(p);
                            }
                        }
                    } else {
                        self.mode = Mode::Wrap;
                    }
                    if let Some(a) = r.assets {
                        let p = PathBuf::from(a);
                        if p.exists() {
                            self.assets_dir = Some(p);
                        }
                    }
                    if let Some(o) = r.out {
                        let p = PathBuf::from(o);
                        if p.exists() {
                            self.out_dir = Some(p);
                        }
                    }
                    if let Some(l) = r.label {
                        self.label = l;
                    }
                }
            }
            Msg::Preview => {
                let Some(dir) = self.assets_dir.clone() else {
                    self.log.push("اختار مجلد الملفات الأول.".into());
                    return Task::none();
                };
                let index = dir.join("index.html");
                if !index.exists() {
                    self.log
                        .push("مفيش index.html في المجلد ده، مفيش حاجة أعرضها.".into());
                    return Task::none();
                }
                diag::step(&format!("preview: opening {}", index.display()));
                open_path(&index);
                self.log
                    .push("فتحت الصفحة في المتصفح الافتراضي.".into());
            }
            Msg::Build => {
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                self.log.clear();
                self.log.push("جاري البناء...".into());
                let mode = self.mode;
                let apk = self.apk_path.clone();
                let assets = self.assets_dir.clone();
                let out = self.out_dir.clone();
                let label = if self.label.trim().is_empty() {
                    None
                } else {
                    Some(self.label.trim().to_string())
                };
                let icon = self
                    .icon_path
                    .as_ref()
                    .and_then(|p| std::fs::read(p).ok());
                return Task::perform(
                    async move { run_build(mode, apk, assets, out, label, icon) },
                    Msg::BuildDone,
                );
            }
            Msg::BuildDone(Ok(report)) => {
                self.busy = false;
                self.log = report.log;
                self.log.push(String::new());
                self.log.push("تم. الملف الجاهز:".into());
                self.log.push(report.output.display().to_string());
                self.last_output = Some(report.output.clone());
                // Remember this project for one-click reopening.
                self.recents.insert(
                    0,
                    Recent {
                        mode: if self.mode == Mode::Swap { "swap" } else { "wrap" }.into(),
                        apk: self.apk_path.as_ref().map(|p| p.display().to_string()),
                        assets: self.assets_dir.as_ref().map(|p| p.display().to_string()),
                        out: self.out_dir.as_ref().map(|p| p.display().to_string()),
                        label: Some(self.label.clone()),
                        at: now_secs(),
                    },
                );
                self.recents.truncate(6);
                save_recents(&self.recents);
            }
            Msg::BuildDone(Err(e)) => {
                self.busy = false;
                self.log.push(format!("فشل البناء: {e}"));
            }
            Msg::Install => {
                let Some(apk) = self.last_output.clone() else {
                    return Task::none();
                };
                let Some(adb) = self.adb.clone() else {
                    self.log.push(
                        "adb مش موجود على الجهاز، فالتثبيت التلقائي مش متاح. نزّل platform-tools لو عايزه."
                            .into(),
                    );
                    return Task::none();
                };
                self.log.push("جاري التثبيت على الموبايل...".into());
                return Task::perform(async move { install(&adb, &apk) }, Msg::InstallDone);
            }
            Msg::InstallDone(out) => {
                for line in out.lines() {
                    if !line.trim().is_empty() {
                        self.log.push(line.to_string());
                    }
                }
            }
            Msg::OpenOutput(path) => open_in_explorer(&path),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Msg> {
        let title = text("مُجمِّع APK البسيط").size(28);
        let subtitle = text("حوّل ملفات HTML و JSON إلى APK كامل وموقَّع، أو عدّل APK موجود").size(14);

        let mode_row = row![
            radio("APK جديد من ملفاتي", Mode::Wrap, Some(self.mode), Msg::ModeSelected),
            radio("تعديل APK موجود", Mode::Swap, Some(self.mode), Msg::ModeSelected),
        ]
        .spacing(24);

        let drop_hint = if self.hovering {
            "أفلت الملف هنا"
        } else {
            "اسحب APK أو مجلد ملفات وأفلته على الشاشة"
        };

        let paths = self.paths_panel();
        let identity = self.identity_panel();
        let info = self.info_panel();
        let env = self.env_panel();

        let ready = self.assets_dir.is_some()
            && self.out_dir.is_some()
            && (self.mode == Mode::Wrap || self.apk_path.is_some())
            && !self.busy
            && (self.mode == Mode::Swap || !TEMPLATE_APK.is_empty());

        let mut build_btn = button(text("ابنِ الـ APK").size(18)).padding([10, 36]);
        if ready {
            build_btn = build_btn.on_press(Msg::Build);
        }

        let mut install_btn = button(text("ثبّت على الموبايل")).padding([10, 18]);
        if self.last_output.is_some() && self.adb.is_some() && !self.busy {
            install_btn = install_btn.on_press(Msg::Install);
        }

        let mut open_btn = button(text("افتح مكان الملف")).padding([10, 18]);
        if let Some(p) = &self.last_output {
            open_btn = open_btn.on_press(Msg::OpenOutput(p.clone()));
        }

        let mut preview_btn = button(text("معاينة HTML")).padding([10, 18]);
        if self.assets_dir.is_some() {
            preview_btn = preview_btn.on_press(Msg::Preview);
        }

        let mut log_col = column![].spacing(3);
        for line in self.log.iter().rev() {
            log_col = log_col.push(text(line.clone()).size(12));
        }
        let log_view = container(scrollable(log_col))
            .height(Length::Fixed(170.0))
            .width(Length::Fill)
            .padding(8)
            .style(container::bordered_box);

        // Build the window in groups so a rendering fault can be pinned to one
        // group: APKSC_VIEW=N builds only the first N groups. Unset means the
        // whole window, which is what everybody gets.
        let level = view_level();

        let mut content = column![title, subtitle]
            .spacing(10)
            .padding(20)
            .width(Length::Fill);

        if level >= 1 {
            content = content.push(text(drop_hint).size(13)).push(mode_row);
        }
        if level >= 2 {
            content = content.push(paths);
        }
        if level >= 3 {
            content = content.push(identity);
        }
        if level >= 4 {
            content = content.push(info);
        }
        if level >= 5 {
            content =
                content.push(row![preview_btn, build_btn, install_btn, open_btn].spacing(10));
        }
        if level >= 6 {
            content = content.push(log_view);
        }
        if level >= 7 {
            content = content.push(self.recents_panel());
        }
        if level >= 8 {
            content = content.push(env);
        }

        if level >= 9 {
            container(scrollable(content))
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            container(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }
    }

    fn paths_panel(&self) -> Element<'_, Msg> {
        let apk = self
            .apk_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "لسه مختارش APK".into());
        let assets = self
            .assets_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "لسه مختارش مجلد".into());
        let out = self
            .out_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "لسه مختارش مكان".into());

        let mut col = column![].spacing(8);
        if self.mode == Mode::Swap {
            col = col.push(
                row![
                    button(text("اختار ملف APK")).on_press(Msg::PickApk),
                    text(apk).size(12),
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center),
            );
        }
        col.push(
            row![
                button(text("اختار مجلد الملفات")).on_press(Msg::PickAssets),
                text(assets).size(12),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
        )
        .push(
            row![
                button(text("اختار مكان الحفظ")).on_press(Msg::PickOut),
                text(out).size(12),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
        )
        .into()
    }

    fn identity_panel(&self) -> Element<'_, Msg> {
        let icon = self
            .icon_path
            .as_ref()
            .map(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string())
            })
            .unwrap_or_else(|| "مفيش أيقونة مخصوصة".into());

        let mut clear_btn = button(text("شيل الأيقونة"));
        if self.icon_path.is_some() {
            clear_btn = clear_btn.on_press(Msg::ClearIcon);
        }

        let mut label_row = row![
            text("اسم التطبيق").size(13),
            text_input("اسم التطبيق على الموبايل", &self.label)
                .on_input(Msg::LabelChanged)
                .width(Length::Fixed(260.0)),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        if self.mode == Mode::Swap && self.apk_meta.is_some() {
            label_row = label_row.push(button(text("اسم الـAPK")).on_press(Msg::UseApkLabel));
        }

        column![
            label_row,
            row![
                button(text("اختار أيقونة PNG")).on_press(Msg::PickIcon),
                text(icon).size(12),
                clear_btn,
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(8)
        .into()
    }

    fn info_panel(&self) -> Element<'_, Msg> {
        let Some(meta) = &self.apk_meta else {
            return Space::with_height(0).into();
        };
        let mut rows: Vec<(&str, String)> = Vec::new();
        rows.push((
            "Package",
            meta.package.clone().unwrap_or_else(|| "غير معروف".into()),
        ));
        rows.push((
            "Version name",
            meta.version_name.clone().unwrap_or_else(|| "-".into()),
        ));
        rows.push((
            "Version code",
            meta.version_code
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into()),
        ));
        rows.push((
            "minSdk / targetSdk",
            format!(
                "{} / {}",
                meta.min_sdk
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".into()),
                meta.target_sdk
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".into())
            ),
        ));
        rows.push((
            "الاسم الحالي",
            if meta.label_is_reference {
                "مرجع في resources (مش مقروء)".into()
            } else {
                meta.label.clone().unwrap_or_else(|| "-".into())
            },
        ));
        rows.push((
            "Permissions",
            if meta.permissions.is_empty() {
                "مفيش".into()
            } else {
                meta.permissions
                    .iter()
                    .map(|p| p.rsplit('.').next().unwrap_or(p).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        ));
        rows.push((
            "WebView app",
            if meta.is_webview {
                "نعم".into()
            } else {
                "لأ".into()
            },
        ));
        rows.push((
            "أيقونات PNG قابلة للتغيير",
            meta.icon_entries.len().to_string(),
        ));

        let mut col = column![text("بيانات الـAPK").size(14)].spacing(3);
        for (k, v) in rows {
            col = col.push(text(format!("{k}: {v}")).size(12));
        }
        container(col)
            .width(Length::Fill)
            .padding(10)
            .style(container::bordered_box)
            .into()
    }

    fn recents_panel(&self) -> Element<'_, Msg> {
        if self.recents.is_empty() {
            return Space::with_height(0).into();
        }
        let mut col = column![text("آخر المشاريع").size(13)].spacing(4);
        for (i, r) in self.recents.iter().enumerate() {
            let name = r
                .assets
                .as_ref()
                .and_then(|a| Path::new(a).file_name().map(|n| n.to_string_lossy().into_owned()))
                .or_else(|| {
                    r.apk
                        .as_ref()
                        .and_then(|a| Path::new(a).file_name().map(|n| n.to_string_lossy().into_owned()))
                })
                .unwrap_or_else(|| "مشروع".into());
            let kind = if r.mode == "swap" { "تعديل" } else { "جديد" };
            col = col.push(
                button(text(format!("{name}  ({kind})")).size(12)).on_press(Msg::OpenRecent(i)),
            );
        }
        container(col)
            .width(Length::Fill)
            .padding(8)
            .style(container::bordered_box)
            .into()
    }

    fn env_panel(&self) -> Element<'_, Msg> {
        let mut col = column![text("فحص البيئة (اختياري)").size(12)].spacing(2);
        for r in &self.env_rows {
            let mark = if r.found { "موجود ✓" } else { "مش موجود ✗" };
            col = col.push(text(format!("{}: {} {}", r.name, mark, r.detail)).size(11));
        }
        container(col)
            .width(Length::Fill)
            .padding(8)
            .style(container::bordered_box)
            .into()
    }
}

/// How much of the window to build. `APKSC_VIEW=N` limits it to the first N
/// groups; anything else, or no variable at all, builds everything.
fn view_level() -> usize {
    std::env::var("APKSC_VIEW")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(9)
}

fn default_out_dir() -> Option<PathBuf> {
    let profile = std::env::var("USERPROFILE").ok()?;
    let desktop = PathBuf::from(&profile).join("Desktop");
    let base = if desktop.exists() {
        desktop
    } else {
        PathBuf::from(profile)
    };
    let dir = base.join("APK");
    Some(dir)
}

fn run_build(
    mode: Mode,
    apk: Option<PathBuf>,
    assets: Option<PathBuf>,
    out: Option<PathBuf>,
    label: Option<String>,
    icon: Option<Vec<u8>>,
) -> Result<BuildReport, String> {
    let assets = assets.ok_or("اختار مجلد الملفات الأول")?;
    let out = out.ok_or("اختار مكان الحفظ الأول")?;
    let ks = keystore_dir();
    let mut log: Vec<String> = Vec::new();

    let identity = apkcore::apk::Identity {
        label: label.as_deref(),
        icon_png: icon.as_deref(),
    };

    let outcome = match mode {
        Mode::Wrap => {
            if TEMPLATE_APK.is_empty() {
                return Err(
                    "النسخة دي اتبنت من غير قالب WebView - نزّل النسخة الرسمية من صفحة Releases"
                        .into(),
                );
            }
            log.push("بنية APK جديد من ملفاتك...".into());
            apkcore::apk::build_wrap(TEMPLATE_APK, &assets, &out, &ks, &identity)
                .map_err(|e| e.to_string())?
        }
        Mode::Swap => {
            let apk = apk.ok_or("اختار ملف APK الأول")?;
            log.push("بفتح الـAPK وبدّل الملفات...".into());
            apkcore::apk::build_swap(&apk, &assets, &out, &ks, &identity).map_err(|e| e.to_string())?
        }
    };

    for w in &outcome.warnings {
        use apkcore::apk::Warn::*;
        let line = match w {
            SignatureReplaced => "التوقيع الأصلي اتبدل بتوقيع البرنامج.".to_string(),
            NoAssetsDir => {
                "الـAPK ده مفيهوش مجلد assets - الملفات اتضافت لكن غالبًا التطبيق مش هيقرأها.".to_string()
            }
            DexNoAssets => {
                "ده تطبيق كود فقط؛ تعديله الصح محتاج تفكيك smali/dex، وده خارج نطاق الأداة دي.".to_string()
            }
            Replaced(n) => format!("اتبدل {n} ملف جوه الـAPK."),
            Added(n) => format!("اتضاف {n} ملف جديد."),
            NoIndexHtml => {
                "مفيش index.html في المجلد - التطبيق هيفتح على صفحة فاضية.".to_string()
            }
            LabelChanged(l) => format!("اسم التطبيق اتغيّر إلى: {l}"),
            LabelUnsupported => {
                "الـAPK ده مفيهوش اسم تطبيق في الـmanifest يتغيّر، فالاسم اتساب زي ما هو.".to_string()
            }
            IconChanged(n) => format!("اتغيّرت {n} أيقونة من أيقونات التطبيق."),
            IconUnsupported => {
                "مش قادر أغيّر الأيقونة في الـAPK ده: مفيش ملفات PNG بالمقاسات المعروفة. الأيقونة اتسابت زي ما هي.".to_string()
            }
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

fn install(adb: &str, apk: &Path) -> String {
    let devices = std::process::Command::new(adb)
        .arg("devices")
        .output();
    let list = match devices {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(e) => return format!("تعذّر تشغيل adb: {e}"),
    };
    let connected = list
        .lines()
        .skip(1)
        .any(|l| l.trim().ends_with("device"));
    if !connected {
        return "مفيش موبايل متوصل. وصّل الكابل وفعّل USB debugging وبعدين جرّب تاني.".into();
    }
    match std::process::Command::new(adb)
        .arg("install")
        .arg("-r")
        .arg(apk)
        .output()
    {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            s.push_str(&String::from_utf8_lossy(&o.stderr));
            if o.status.success() {
                format!("تم التثبيت.\n{s}")
            } else {
                format!("فشل التثبيت.\n{s}")
            }
        }
        Err(e) => format!("تعذّر تشغيل adb: {e}"),
    }
}

#[cfg(windows)]
fn open_in_explorer(path: &Path) {
    let arg = format!("/select,{}", path.display());
    let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
}

#[cfg(not(windows))]
fn open_in_explorer(_path: &Path) {}

#[cfg(windows)]
fn open_path(path: &Path) {
    // Explorer opens the file with its default program through ShellExecute,
    // without a command shell parsing the path. A folder or file name with
    // `&`, `|` or quotes therefore cannot start a second command.
    let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
}

#[cfg(not(windows))]
fn open_path(_path: &Path) {}

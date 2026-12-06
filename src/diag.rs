//! Startup diagnostics.
//!
//! The app is built with the Windows GUI subsystem, so nothing it writes to
//! stdout ever reaches a console and a crash before the window opens looks
//! exactly like "I double clicked it and nothing happened". This module fixes
//! that: from the first instruction of `main` it writes `startup.log` next to
//! the exe (falling back to %APPDATA%, then %TEMP%), records every startup
//! step, installs a panic hook that captures the panic message, its location
//! and a backtrace, and offers a `--diag` mode that reports the startup
//! environment without creating a window.
//!
//! تشخيص بدء التشغيل: البرنامج مبني بواجهة Windows الرسومية، فأي رسالة خطأ
//! قبل ظهور النافذة تضيع تمامًا ويبان كأنه "مش بيفتح". الوحدة دي بتكتب ملف
//! startup.log جانب الملف التنفيذي من أول سطر في main، وتسجّل أي panic مع
//! موضعه ومسار الاستدعاء، وفيها وضع `--diag` يطبع معلومات البيئة من غير ما
//! يفتح نافذة.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

struct Log {
    file: File,
    path: PathBuf,
    start: Instant,
}

static LOG: OnceLock<Mutex<Option<Log>>> = OnceLock::new();

fn cell() -> &'static Mutex<Option<Log>> {
    LOG.get_or_init(|| Mutex::new(None))
}

/// Directory the exe lives in. That is where the log goes first, because that
/// is the folder the user unzipped and can actually find.
pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Same folder the app keeps its signing key and recent projects in.
pub fn app_data_dir() -> PathBuf {
    std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("APKSimpleCompiler")
}

fn candidates() -> Vec<PathBuf> {
    vec![
        exe_dir().join("startup.log"),
        app_data_dir().join("startup.log"),
        std::env::temp_dir().join("apk-simple-compiler-startup.log"),
    ]
}

/// Where this run is writing its log, once `init` has found a writable place.
pub fn log_path() -> Option<PathBuf> {
    let guard = cell().lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map(|l| l.path.clone())
}

fn show_console() -> bool {
    cfg!(feature = "console")
}

fn write_line(line: &str) {
    let mut guard = cell().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(log) = guard.as_mut() {
        let _ = log.file.write_all(line.as_bytes());
        let _ = log.file.flush();
    }
    drop(guard);
    if show_console() {
        let mut out = std::io::stdout();
        let _ = out.write_all(line.as_bytes());
        let _ = out.flush();
    }
}

/// Record one startup step. Timestamps are relative to the start of `main`, so
/// a log that stops after 0.4s points at the window/event-loop creation and a
/// log that reaches `App::init` means the window did come up.
pub fn step(msg: &str) {
    let stamp = {
        let guard = cell().lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(log) => format!("{:>8.3}s", log.start.elapsed().as_secs_f64()),
            None => "       ?s".to_string(),
        }
    };
    write_line(&format!("[{stamp}] {msg}\n"));
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic with a non-text payload".to_string()
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".to_string());
        step(&format!("PANIC at {location}: {payload}"));
        let backtrace = std::backtrace::Backtrace::force_capture();
        step(&format!("backtrace:\n{backtrace}"));
        previous(info);
    }));
}

/// Call this as the very first statement of `main`.
pub fn init() {
    for path in candidates() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if path.exists() {
            // Keep the previous run's log: the crash we are chasing may be the
            // run before this one.
            let _ = std::fs::rename(&path, path.with_extension("prev.log"));
        }
        if let Ok(file) = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)
        {
            *cell().lock().unwrap_or_else(|e| e.into_inner()) = Some(Log {
                file,
                path,
                start: Instant::now(),
            });
            break;
        }
    }

    install_panic_hook();

    let log = log_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "(could not open any log file)".to_string());
    step(&format!(
        "=== APK Simple Compiler {} starting ===",
        env!("CARGO_PKG_VERSION")
    ));
    step(&format!("log file: {log}"));
    step(&format!(
        "exe: {} ({} bits)",
        std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "?".into()),
        std::mem::size_of::<usize>() * 8
    ));
    step(&format!(
        "cwd: {}",
        std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "?".into())
    ));
    step(&format!(
        "build: {}",
        if cfg!(feature = "console") {
            "console diagnostic build"
        } else {
            "windowed build"
        }
    ));
}

pub fn wants_diag() -> bool {
    std::env::args()
        .skip(1)
        .any(|a| a == "--diag" || a == "-diag" || a == "/diag")
}

fn can_write(dir: &PathBuf) -> String {
    let probe = dir.join(".apk-simple-compiler-write-test");
    match std::fs::write(&probe, b"x") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            "writable".to_string()
        }
        Err(e) => format!("NOT writable ({e})"),
    }
}

fn cmd_output(program: &str, args: &[&str]) -> String {
    match std::process::Command::new(program).args(args).output() {
        Ok(out) => {
            let mut s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if s.is_empty() {
                s = err;
            }
            if s.is_empty() {
                format!("(no output, exit {})", out.status)
            } else {
                s
            }
        }
        Err(e) => format!("could not run {program}: {e}"),
    }
}

/// `--diag`: report everything that can stop the app from starting, without
/// opening a window. Works even when the window itself is what is broken.
pub fn write_report() {
    step("diag: writing the startup report");

    let dir = exe_dir();
    let exe = std::env::current_exe().ok();
    let exe_size = exe
        .as_ref()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| format!("{} bytes", m.len()))
        .unwrap_or_else(|| "?".into());

    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "APK Simple Compiler {} - startup report",
        env!("CARGO_PKG_VERSION")
    ));
    lines.push(format!(
        "build: {}",
        if cfg!(feature = "console") {
            "console diagnostic build"
        } else {
            "windowed build"
        }
    ));
    lines.push(format!(
        "exe: {} ({exe_size}, {} bits)",
        exe.as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "?".into()),
        std::mem::size_of::<usize>() * 8
    ));
    lines.push(format!("exe folder: {} - {}", dir.display(), can_write(&dir)));
    lines.push(format!(
        "windows: {}",
        cmd_output("cmd", &["/C", "ver"])
    ));
    lines.push(format!(
        "architecture: {}",
        std::env::var("PROCESSOR_ARCHITECTURE").unwrap_or_else(|_| "?".into())
    ));
    lines.push(format!(
        "cwd: {}",
        std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "?".into())
    ));
    let appdata = app_data_dir();
    lines.push(format!(
        "app data: {} - {}",
        appdata.display(),
        can_write(&appdata)
    ));
    lines.push(format!(
        "temp: {}",
        std::env::temp_dir().display()
    ));
    lines.push(format!(
        "log: {}",
        log_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(none)".into())
    ));
    lines.push(format!(
        "template apk embedded: {}",
        if crate::TEMPLATE_APK.is_empty() {
            "no (wrap mode unavailable)"
        } else {
            "yes"
        }
    ));
    lines.push(format!(
        "files next to the exe: {}",
        std::fs::read_dir(&dir)
            .map(|d| d
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(", "))
            .unwrap_or_else(|e| format!("(could not list: {e})"))
    ));

    for line in &lines {
        step(line);
    }

    // A copy the user can open and send without hunting for startup.log.
    let report = format!("{}\n", lines.join("\r\n"));
    let report_path = log_path()
        .and_then(|p| p.parent().map(|d| d.join("diag.txt")))
        .unwrap_or_else(|| dir.join("diag.txt"));
    let _ = std::fs::write(&report_path, report);

    if !show_console() {
        // The windowed build has no console attached even when launched from
        // cmd, so show the report instead of printing it into the void.
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("notepad").arg(&report_path).spawn();
        }
    }
    step(&format!("diag: report written to {}", report_path.display()));
}

/// Record a fatal startup error, show it to the user, and leave the log behind.
pub fn fatal(msg: &str) {
    step(&format!("FATAL: {msg}"));
    let log = log_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "(no log file)".into());
    #[cfg(windows)]
    message_box(&format!(
        "البرنامج مش قادر يفتح النافذة.\n\n{msg}\n\nالتفاصيل اتسجلت في الملف:\n{log}\n\nابعت الملف ده عشان نعرف السبب.",
    ));
    #[cfg(not(windows))]
    eprintln!("FATAL: {msg} (log: {log})");
}

#[cfg(windows)]
fn message_box(text: &str) {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            hwnd: *mut core::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            utype: u32,
        ) -> i32;
    }

    let wide: Vec<u16> = std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let caption: Vec<u16> = std::ffi::OsStr::new("APK Simple Compiler")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    const MB_ICONERROR: u32 = 0x0000_0010;
    // SAFETY: both strings are NUL terminated and outlive the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide.as_ptr(),
            caption.as_ptr(),
            MB_ICONERROR,
        );
    }
}

//! The preview window: a single, scoped WebView2 window that renders the
//! user's chosen `index.html`.
//!
//! The main window is native Rust with no webview of any kind. This module is
//! the only place a webview exists, it runs on its own thread with its own
//! window, and it does nothing except display one local HTML file. If the
//! WebView2 runtime is missing, the caller gets an error back and can fall
//! back to opening the page in the default browser.
//!
//! نافذة المعاينة: نافذة واحدة فقط تعرض ملف index.html المختار، وتعمل على
//! خيط منفصل. لا يوجد أي webview داخل الواجهة الأساسية للبرنامج، وإذا كان
//! WebView2 غير مثبَّت يُعاد خطأ واضح بدل أن يتعطل البرنامج.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

/// A `file://` URL for a local path, in the form WebView2 expects.
fn file_url(path: &Path) -> String {
    let s = path.display().to_string().replace('\\', "/");
    let s = s.trim_start_matches('/').to_string();
    format!("file:///{s}")
}

/// Open a preview window for `html_path` and report whether the webview was
/// created. The window keeps running on its own thread after that.
pub fn open(html_path: PathBuf, title: String) -> Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = run_window(html_path, title, tx.clone());
        if let Err(e) = result {
            let _ = tx.send(Err(e));
        }
    });
    rx
}

#[cfg(windows)]
fn run_window(html_path: PathBuf, title: String, tx: Sender<Result<(), String>>) -> Result<(), String> {
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowAttributes, WindowId};

    struct Preview {
        url: String,
        title: String,
        tx: Option<Sender<Result<(), String>>>,
        window: Option<Window>,
        webview: Option<wry::WebView>,
    }

    impl ApplicationHandler for Preview {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let attrs = WindowAttributes::default()
                .with_title(self.title.clone())
                .with_inner_size(winit::dpi::LogicalSize::new(430.0, 780.0));
            let window = match event_loop.create_window(attrs) {
                Ok(w) => w,
                Err(e) => {
                    if let Some(tx) = self.tx.take() {
                        let _ = tx.send(Err(format!("could not create the preview window: {e}")));
                    }
                    event_loop.exit();
                    return;
                }
            };
            match wry::WebViewBuilder::new()
                .with_url(self.url.clone())
                .build(&window)
            {
                Ok(webview) => {
                    self.webview = Some(webview);
                    self.window = Some(window);
                    if let Some(tx) = self.tx.take() {
                        let _ = tx.send(Ok(()));
                    }
                }
                Err(e) => {
                    if let Some(tx) = self.tx.take() {
                        let _ = tx.send(Err(format!(
                            "WebView2 is not available: {e}. Install the Microsoft Edge WebView2 runtime, or use \"Open in browser\"."
                        )));
                    }
                    event_loop.exit();
                }
            }
        }

        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            _id: WindowId,
            event: WindowEvent,
        ) {
            if let WindowEvent::CloseRequested = event {
                event_loop.exit();
            }
        }
    }

    let event_loop = EventLoop::new().map_err(|e| format!("preview event loop: {e}"))?;
    let mut app = Preview {
        url: file_url(&html_path),
        title,
        tx: Some(tx),
        window: None,
        webview: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("preview window: {e}"))
}

#[cfg(not(windows))]
fn run_window(_html: PathBuf, _title: String, _tx: Sender<Result<(), String>>) -> Result<(), String> {
    Err("the in-app preview is Windows only".into())
}

#[cfg(test)]
mod tests {
    use super::file_url;

    #[test]
    fn builds_file_url() {
        let p = std::path::Path::new(r"C:\Users\me\app\index.html");
        assert_eq!(file_url(p), "file:///C:/Users/me/app/index.html");
    }
}

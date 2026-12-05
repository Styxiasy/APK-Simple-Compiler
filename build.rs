// Embeds the WebView template APK used by "wrap" mode.
//
// CI builds resources/template.apk with the Android SDK before compiling the
// app (see ci/build-template.ps1). When the file is absent (local dev without
// the SDK), an empty placeholder is embedded instead and the app reports wrap
// mode as unavailable instead of failing to compile.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("template.apk");
    let src = PathBuf::from("resources").join("template.apk");
    println!("cargo:rerun-if-changed=resources/template.apk");
    if src.exists() {
        fs::copy(&src, &out).expect("copy template.apk");
    } else {
        fs::write(&out, b"").expect("write placeholder template.apk");
    }
}

# APK Simple Compiler

برنامج Windows يحوّل ملفات HTML و JSON إلى ملف APK كامل وموقَّع، مكتوب بلغة Rust دون Java أو Android SDK.

A Windows app that turns your files (HTML, JSON and anything else) into a complete, signed APK that installs on a phone straight away.

Written entirely in Rust with a native GUI, no webview inside the app. It does not need Java or the Android SDK on your PC.

## Run it

نزّل الملف التنفيذي من صفحة Releases وشغّله على Windows 10 أو 11 بنسخة 64-bit.

1. Download `apk-simple-compiler.exe` from the [Releases](../../releases) page.
2. Run it. If SmartScreen shows a warning, choose "More info", then "Run anyway". The exe is not signed with a paid certificate.
3. Windows 10 and 11, 64-bit.

## The two modes

وضعان: إنشاء APK جديد من ملفاتك، أو تعديل APK موجود بإعادة توقيعه.

### 1. New APK from my files

اختر مجلدًا يحتوي على `index.html` ليُنتج البرنامج ملف APK كاملًا وموقَّعًا.

- Choose a folder with your files. It must contain `index.html`, because the app opens it on launch.
- The app packs those files into a ready WebView app and writes `<folder name>-signed.apk`.
- Everything runs offline from inside the file. The INTERNET permission is included in case your files need it.
- The app name on the phone is fixed in this version: **WebApp**.

### 2. Edit an existing APK

اختر ملف APK ومجلدًا لاستبدال محتويات `assets/` وإعادة التوقيع.

- Choose an APK you already have, plus a folder with your files.
- Your files replace or add entries under `assets/` inside the APK: your `index.html` goes to `assets/index.html`, and a `www` folder in your folder goes to `assets/www/`. The APK is then signed again.
- The result is `<file name>-resigned.apk`.

## Signing

مفتاح واحد يديره البرنامج في `%APPDATA%\APKSimpleCompiler\keys`، مع توقيع v1 و v2 معًا.

- On first run the app creates its own signing key and stores it in `%APPDATA%\APKSimpleCompiler\keys`.
- Every APK is signed with that same key, with no prompts.
- Both APK Signature Scheme v1 (JAR) and v2 are written, so the APK installs on Android 7 through 15.
- **Important:** if you delete that folder the key is gone, and any future update to your apps is treated as a different app. You would have to uninstall and install fresh.
- A re-signed APK cannot install as an update over the original app because the signature differs. Uninstall the original first, then install.

## Limits, stated plainly

لا يفكك البرنامج الشيفرة، ولا يدعم Split APKs، ولا يحدّث فوق توقيع مختلف.

- The app does not decompile code. Editing `.dex` files or the compiled XML inside an APK is out of scope.
- If you pick an APK with no `assets/` folder, the app warns you instead of producing a broken file.
- Apps that check their own signature (some games and banking apps) may refuse a modified copy. That is the app's own behaviour, not a defect in the file.
- Split APKs are not supported.
- The environment check in the app (Java, apksigner, zipalign, aapt2) is informational only. The app works fully without them.

## Build from source

تحتاج Rust stable فقط، وقالب WebView يُبنى تلقائيًا في GitHub Actions.

- You need stable [Rust](https://rustup.rs/) only.
- `cargo build --release` produces the exe.
- Wrap mode needs `resources/template.apk`. GitHub Actions builds it from `template/` with the runner's Android SDK (`ci/build-template.ps1`). Without it the app says wrap mode is unavailable in that build.
- Signature tests: `cargo test --manifest-path core/Cargo.toml`. When `apksigner` is present, the test verifies the signed APK with it for real.

## How it works

إعادة كتابة zip بمحاذاة `zipalign`، وتوقيع v1 و v2 مكتوبان بالكامل بلغة Rust.

- Zip rewriting keeps untouched entries' compressed bytes as they are, and aligns STORED entries the way `zipalign` does: 4 bytes, and 4096 for `.so` files.
- v1 signing writes `META-INF/MANIFEST.MF`, `META-INF/CERT.SF` and a PKCS#7 SignedData block built by hand.
- v2 signing inserts an APK Signing Block before the central directory, with ECDSA P-256 and SHA-256.
- The WebView template loads `assets/www/index.html` with JavaScript and DOM storage enabled.

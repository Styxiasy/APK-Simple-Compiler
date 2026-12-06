# APK Simple Compiler

برنامج Windows يحوّل ملفات HTML و JSON إلى ملف APK كامل وموقَّع، ويعدّل ملفات APK الموجودة.

A Windows app that turns your files (HTML, JSON and anything else) into a complete, signed APK that installs on a phone straight away, or rebuilds an APK you already have.

Written entirely in Rust with a native GUI and no webview of its own. It does not need Java or the Android SDK on your PC.

## Run it

نزّل الملف التنفيذي من صفحة Releases وشغّله على Windows 10 أو 11.

1. Download `apk-simple-compiler.exe` from the [Releases](../../releases) page.
2. Run it. If SmartScreen shows a warning, choose "More info", then "Run anyway". The exe is not signed with a paid certificate.
3. Windows 10 and 11, 64-bit.

### If it does not open

لو البرنامج مش بيفتح خالص: جانب الملف التنفيذي فيه ملف `startup.log`. ابعت الملف ده، جواه كل خطوة وصلها البرنامج وسبب التوقف.

Every launch writes `startup.log` next to the exe. If that folder is read-only it writes to `%APPDATA%\APKSimpleCompiler\startup.log`, and failing that to `%TEMP%`. The log records each startup step with a timestamp. If the app panics it records the panic message, the source location and a backtrace. The previous run's log is kept as `startup.prev.log`, and a window that cannot be created now shows a message box with the reason and the log path instead of exiting silently.

If it still does not open:

1. Read `startup.log`. If it stops before the line `App::init called`, the window itself could not be created, and the line before the stop says what failed.
2. For a live log, download `apk-simple-compiler-console.exe` from the same release, open `cmd` in that folder, and run it. The same log prints in the console.
3. `apk-simple-compiler-console.exe --diag` writes `diag.txt` without opening a window: Windows version, architecture, whether the exe folder and the app-data folder are writable, the exe size, the embedded template status, and the files sitting next to the exe.

## Drag and drop

اسحب ملف APK أو مجلد الملفات وأفلته على نافذة البرنامج.

Drop an APK on the window and it switches to edit mode and reads it. Drop a folder and it becomes the source folder. Drop a PNG and it becomes the app icon.

## The two modes

وضعان: إنشاء APK جديد من ملفاتك، أو تعديل APK موجود بإعادة توقيعه.

### 1. New APK from my files

اختر مجلدًا يحتوي على `index.html` ليُنتج البرنامج ملف APK كاملًا وموقَّعًا.

- Choose a folder with your files. It must contain `index.html`, because the app opens it on launch.
- The app packs those files into a ready WebView app and writes `<folder name>-signed.apk`.
- Everything runs offline from inside the file. The INTERNET permission is included in case your files need it.
- The app name defaults to `WebApp` unless you set one (see below).

### 2. Edit an existing APK

اختر ملف APK ومجلدًا لاستبدال محتويات `assets/` وإعادة التوقيع.

- Choose an APK you already have, plus a folder with your files.
- Your files replace or add entries under `assets/` inside the APK: your `index.html` goes to `assets/index.html`, and a `www` folder in your folder goes to `assets/www/`. The APK is then signed again.
- The result is `<file name>-resigned.apk`.

## APK details panel

بيانات الملف: اسم الحزمة، والإصدار، ومستويات SDK، والصلاحيات.

As soon as an APK is chosen, the app reads its binary `AndroidManifest.xml` and shows: package name, version name and code, min and target SDK, permissions, the current app label, whether it looks like a WebView app, and how many launcher icons can be replaced. Everything shown is read from the file. A value stored as a reference into `resources.arsc` is shown as a reference rather than resolved to a number the app did not read.

## App name and icon

يمكنك تغيير اسم التطبيق وأيقونته من داخل البرنامج.

- **Name:** type a new label. In an APK the app builds, this is a plain manifest change. In an APK you drop in, the app rewrites the `android:label` attribute in the binary manifest, then reads the manifest back to confirm the change before writing the APK. If that APK has no label attribute, the app says so and builds without changing it.
- **Icon:** choose a PNG. The app re-encodes it at exactly the pixel size of each launcher icon already in the APK, so no `resources.arsc` editing is involved and densities stay correct.
- For an APK you drop in, the icon can only be changed when its launcher icons are ordinary PNG files at the usual `res/mipmap-*/ic_launcher.png` style paths. If the icon is an adaptive icon or is stored somewhere the app cannot identify safely, it says so plainly and builds without touching the icon.

## Preview

زر المعاينة بيفتح `index.html` في المتصفح الافتراضي بمقاس الموبايل.

Press Preview and the app opens your chosen `index.html` in your default browser. The app contains no webview at all, so preview cannot fail because of a missing WebView2 runtime, and nothing has to be installed for it.

## Install on the phone

التثبيت المباشر يحتاج `adb` و USB debugging.

After a successful build, the Install button runs `adb install -r` on the APK it just wrote and shows the real output. It needs `adb` (Android platform-tools) and a phone with USB debugging enabled. If `adb` is not installed, the button is disabled and the environment panel says so; the app never downloads anything behind your back. `adb` is looked for in `PATH`, in `ANDROID_HOME` / `ANDROID_SDK_ROOT`, and in `%LOCALAPPDATA%\Android\Sdk\platform-tools`.

## Recent projects

آخر المشاريع محفوظة في `%APPDATA%\APKSimpleCompiler\recent.json` وتُفتح بضغطة واحدة.

The last few builds are listed at the bottom of the window; clicking one restores the mode, the APK, the folders and the label. The list is a small JSON file in `%APPDATA%\APKSimpleCompiler`.

## Signing

مفتاح واحد يديره البرنامج في `%APPDATA%\APKSimpleCompiler\keys`، مع توقيع v1 و v2 معًا.

- On first run the app creates its own signing key and stores it in `%APPDATA%\APKSimpleCompiler\keys`.
- Every APK is signed with that same key, with no prompts.
- Both APK Signature Scheme v1 (JAR) and v2 are written, so the APK installs on Android 7 through 15.
- **Important:** if you delete that folder the key is gone, and any future update to your apps is treated as a different app. You would have to uninstall and install fresh.
- A re-signed APK cannot install as an update over the original app because the signature differs. Uninstall the original first, then install.

## Limits, stated plainly

لا يفكك البرنامج الشيفرة، ولا يدعم Split APKs، ولا يغيّر أيقونات لا تكون ملفات PNG معروفة.

- The app does not decompile code. Editing `.dex` files or the compiled XML inside an APK is out of scope.
- Icon replacement is file-level, not a `resources.arsc` editor: adaptive icons and unusual layouts are reported, not guessed at.
- If you pick an APK with no `assets/` folder, the app warns you instead of producing a broken file.
- Apps that check their own signature (some games and banking apps) may refuse a modified copy. That is the app's own behaviour, not a defect in the file.
- Split APKs are not supported.
- The environment check in the app (Java, apksigner, zipalign, aapt2, adb) is informational only, except adb, which the Install button uses when it is present. The app works fully without Java and the Android SDK.

## Build from source

تحتاج Rust stable فقط، وقالب WebView يُبنى تلقائيًا في GitHub Actions.

- You need stable [Rust](https://rustup.rs/) only.
- `cargo build --release` produces the exe.
- Wrap mode needs `resources/template.apk`. GitHub Actions builds it from `template/` with the runner's Android SDK (`ci/build-template.ps1`). Without it the app says wrap mode is unavailable in that build.
- Tests: `cargo test --manifest-path core/Cargo.toml`. With the SDK-built template present they read its real binary manifest, change its label, and verify a signed APK with `apksigner`.

## How it works

إعادة كتابة zip بمحاذاة `zipalign`، وتوقيع v1 و v2، وقارئ AXML مكتوبة كلها بلغة Rust.

- Zip rewriting keeps untouched entries' compressed bytes as they are, and aligns STORED entries the way `zipalign` does: 4 bytes, and 4096 for `.so` files.
- v1 signing writes `META-INF/MANIFEST.MF`, `META-INF/CERT.SF` and a PKCS#7 SignedData block built by hand.
- v2 signing inserts an APK Signing Block before the central directory, with ECDSA P-256 and SHA-256.
- The binary XML reader parses the string pool, resource map and elements. Changing the label appends one string and repoints one attribute, then re-emits the pool in UTF-8; element chunks are copied through untouched.
- The WebView template loads `assets/www/index.html` with JavaScript and DOM storage enabled.

<div align="center">
  <img src="docs/banner.png" width="100%" alt="APK Simple Compiler: a glowing glass Android robot and app package on a dark blue background">
  <h1>APK Simple Compiler</h1>
  <p><b>Turn a folder of web files into a signed Android APK. No Java. No Android SDK.</b></p>
  <p><sub>Or take an APK you already have, swap its web files, and sign it again. Everything runs offline on your PC.</sub></p>
  <p>
    <a href="https://github.com/Styxiasy/APK-Simple-Compiler/releases/latest"><img src="https://img.shields.io/badge/Download-Latest%20Release-22c55e?style=for-the-badge&amp;logo=github&amp;logoColor=white" alt="Download the latest release"></a>
    <a href="https://github.com/Styxiasy/APK-Simple-Compiler/actions/workflows/build-windows.yml"><img src="https://github.com/Styxiasy/APK-Simple-Compiler/actions/workflows/build-windows.yml/badge.svg?branch=main" alt="Build status"></a>
  </p>
  <p>
    <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-1d4ed8?style=for-the-badge&amp;logo=windows11&amp;logoColor=white" alt="64-bit Windows 10 or 11">
    <img src="https://img.shields.io/badge/Version-1.2.3-6366f1?style=for-the-badge" alt="Version 1.2.3">
    <img src="https://img.shields.io/badge/Rust-iced%200.13-dea584?style=for-the-badge&amp;logo=rust&amp;logoColor=white" alt="Built with Rust and iced 0.13">
    <img src="https://img.shields.io/badge/Interface-Arabic%20RTL-8b5cf6?style=for-the-badge" alt="Arabic interface with right-to-left layout">
    <img src="https://img.shields.io/badge/Offline-No%20network-0ea5e9?style=for-the-badge" alt="Works fully offline">
  </p>
</div>

---

## Inside the app

<p align="center">
  <img src="docs/screenshot.png" width="860" alt="The APK Simple Compiler window in a dark theme: mode choice, folder buttons, app name and icon fields, action buttons and the build log">
</p>

<p align="center"><sub>The whole program is one window, with an Arabic interface. Version 1.2.3 on Windows.</sub></p>

## What it does

<table>
  <tr>
    <td align="center" width="50%" valign="top">
      <h3>New APK</h3>
      <p>Start with a folder of HTML, JavaScript, JSON and other web files.</p>
      <p>Get a ready-to-install APK named <code>&lt;folder name&gt;-signed.apk</code>.</p>
    </td>
    <td align="center" width="50%" valign="top">
      <h3>Edit an APK</h3>
      <p>Start with an APK you already have and a folder of web files.</p>
      <p>Get the same APK with your files under <code>assets/</code>, signed again as <code>&lt;file name&gt;-resigned.apk</code>.</p>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/shot-modes.png" width="660" alt="The two mode choices and folder buttons in the app window: new APK from my files, edit an existing APK, files folder and save folder">
</p>

<p align="center"><sub>Choose a mode and your folders. Both modes build offline, on your own machine; the app never downloads anything.</sub></p>

## Get the program

1. Open the [Releases](https://github.com/Styxiasy/APK-Simple-Compiler/releases) page and download `apk-simple-compiler.exe`.
2. Check the file. Open `SHA256SUMS.txt` from the same release, then run this in PowerShell next to the downloaded exe:

   ```powershell
   Get-FileHash .\apk-simple-compiler.exe -Algorithm SHA256
   ```

   The printed hash must match the `apk-simple-compiler.exe` line in `SHA256SUMS.txt`.
3. Run it. If Windows SmartScreen warns about an unknown publisher, click **More info**, then **Run anyway**. The file has no paid code-signing certificate, so this warning is expected (see [Is it safe to use?](#is-it-safe-to-use)).
4. It needs 64-bit Windows 10 or 11. The C runtime is linked statically, so no Visual C++ redistributable is needed.

> [!TIP]
> The release also has `apk-simple-compiler-console.exe`, the same program built with a console for troubleshooting. See [When it will not start](#when-it-will-not-start).

## Is it safe to use?

Shorter version: it runs on your PC, stays offline, and touches only the folders you pick.

- **No network.** The app has no network code, no telemetry, no analytics and no update check. It never downloads files, tools or keys.
- **No admin rights.** It runs as a normal user: no installer, no service and no driver.
- **Only the files you pick.** It reads your files folder and, in edit mode, the APK you choose. It writes the built APK, the `keys` folder and `recent.json` under `%APPDATA%\APKSimpleCompiler`, and its startup log. It does not edit or delete your source files.
- **Your key stays yours.** The signing key is generated on your PC and kept in `%APPDATA%\APKSimpleCompiler\keys`. It is never uploaded or shared.
- **Public source, automated builds.** Every release exe is compiled by GitHub Actions from this repository. The workflow publishes `SHA256SUMS.txt` with each release, so you can confirm the file you downloaded is the one it built.
- **Hardened against bad input.** A damaged or hostile APK gives an error message instead of crashing the app. The APK reader checks every offset and size, and stops at the size each entry declares, so a zip bomb cannot fill your memory. Symbolic links inside your files folder are skipped, so a link cannot pull outside files into the APK or loop forever.
- **Safe output.** Each APK is signed with APK Signature Scheme v1 and v2 over SHA-256, and the log prints the certificate SHA-256 fingerprint.
- **What SmartScreen means.** The exe has no paid code-signing certificate, so SmartScreen shows "unknown publisher". That is about the certificate, not the contents of the file. Verify the hash as shown above, or build the app yourself from source.

What the APKs you build contain:

- The WebView template requests the `INTERNET` permission and allows cleartext (HTTP) traffic, so your own web files can call online services. If you do not need that, edit `template/AndroidManifest.xml` and build from source.
- The page runs with JavaScript, DOM storage and file access for its own assets. Android backup is off, `content://` access is off, and a `file://` page cannot read other origins.
- Only use web files you trust. The app packages them as they are.

## Two minutes to your first APK

The interface is in Arabic. In both modes the window follows the same order: mode choice at the top, then the folder buttons, then the name and icon fields, then the action buttons and the log.

### New APK

1. Pick the first mode, "new APK from my files".
2. Click the button for the files folder and select the folder with your `index.html`.
3. Optionally type an app name and pick a PNG icon.
4. The save folder is already set to `Desktop\APK`. Change it with the save-folder button if you want.
5. Click the build button. The log at the bottom shows the result and the full path of the new file.

### Edit an APK

1. Pick the second mode, "edit an existing APK".
2. Click the APK button and choose the APK. The app reads it and shows its details.
3. Choose the folder with your files. They replace or add files under `assets/` inside the APK.
4. Click the build button. The result is written as `<file name>-resigned.apk`.

> [!NOTE]
> You can also drag and drop onto the window: an APK switches to edit mode and loads it, a folder becomes the files folder, a PNG becomes the app icon.

## How each mode works

### Building a new APK

- Your folder must contain at least one file. If it has no `index.html`, the build still runs, but the log warns that the app will open an empty page.
- Every file in the folder goes under `assets/www/` inside a small WebView template. The template is built into the exe.
- The template's activity loads `file:///android_asset/www/index.html` in a WebView. JavaScript, DOM storage and file access are on, media can play without a tap, and the Back button walks through the WebView history.
- Template facts: package `com.apksimple.webapp`, version 1.0 (code 1), min SDK 24 (Android 7), target SDK 34 (Android 14), the INTERNET permission, and five launcher icon files from `mipmap-mdpi` to `mipmap-xxxhdpi`.

### Editing an existing APK

- Your folder must not be empty. Files are mapped into the APK under `assets/`: `index.html` goes to `assets/index.html`, a `www` folder goes to `assets/www/`.
- Files with the same name replace the old ones; new names are added. The log reports how many were replaced and how many were added.
- Old signature files in `META-INF/` are removed and the APK is signed with your key.
- If the APK has no `assets/` folder, the app still writes the result but warns that the app probably will not read your files. If that APK also has a `.dex` file (a code-only app), a second warning says that changing its code is outside this tool's scope.
- Split APKs (`.apks`, `base.apk` + config APKs) are not supported. The app does not decompile or change `.dex` code or compiled resources.
- Any app that checks its own signature — some games and banking apps do — can refuse to run after it is modified. That is the app's own check, not a bad file.

## App name and icon

<p align="center">
  <img src="docs/shot-identity.png" width="700" alt="The app name field and the PNG icon buttons in the app window">
</p>

**Name.** Type it in the app-name field. Leave the field empty to keep the current name:

- In a new APK, the label is set while the template's manifest is written.
- In an existing APK, the app rewrites the `android:label` value inside the binary `AndroidManifest.xml`, reads the manifest back to confirm the new value, and only then writes the APK. If the APK has no label attribute, the log says so and the name stays unchanged.
- In edit mode a small button next to the field fills it with the APK's current label.

**Icon.** Click the PNG icon button and pick a PNG. The app resizes your image to the exact pixel size of each launcher icon already in the APK and replaces those files, so screen densities stay correct and `resources.arsc` is left alone. It only touches plain PNG files under `res/` whose name is one of `ic_launcher`, `ic_launcher_round`, `app_icon`, `icon` or `appicon`. Adaptive icons and other layouts are reported in the log and left as they are. A clear button next to the icon name removes your choice.

## What the APK details panel shows

When you choose an APK, the app parses its binary manifest and displays only facts read from the file:

- package name, version name, version code;
- min SDK and target SDK;
- current label — if the label is a reference into `resources` (for example `@string/app_name`) the panel says so instead of guessing the text;
- permissions, shortened to the last part of each name (for example `INTERNET`);
- whether it looks like a WebView app (it has an `.html` file under `assets/` or a WebView class in its `.dex`);
- how many launcher PNGs can be replaced.

A summary line above the buttons adds the entry count, the file size in MB, whether an `assets` folder exists, and whether the label can be changed.

## Preview, install and output

<p align="center">
  <img src="docs/shot-actions.png" width="820" alt="The action row in the app window: Preview HTML, Build APK, Install on phone, Open file location">
</p>

<p align="center"><sub>The action row becomes active as each step is ready.</sub></p>

| Control | What it does |
| --- | --- |
| **Preview HTML** | Opens the `index.html` from your files folder in the default browser. It works only after you choose a folder, and it logs a message if there is no `index.html`. The app has no built-in browser, so nothing extra is needed. |
| **Install on phone** | Becomes active after a build, when `adb` is found. It first runs `adb devices`; with no phone connected it logs a message. Then it runs `adb install -r` on the new APK and prints the real output. Connect the phone and turn on USB debugging first. `adb` is searched in `PATH`, in `ANDROID_HOME` and `ANDROID_SDK_ROOT` under `platform-tools`, and in `%LOCALAPPDATA%\Android\Sdk\platform-tools`. The app never downloads `adb`. |
| **Open file location** | Opens File Explorer with the built APK selected. |
| **Recent projects** | At the bottom of the window. Lists the last six successful builds. One click restores the mode, the APK, the folders and the name, as long as the paths still exist. The list is saved in `%APPDATA%\APKSimpleCompiler\recent.json`. |
| **Environment check** | Also at the bottom. A read-only list of Java, apksigner, zipalign, aapt2 and adb, with where each was found. None of them are required to build, except `adb` for the install button. |

## Signing

- On the first build, the app creates one signing key on your PC and keeps it in `%APPDATA%\APKSimpleCompiler\keys` as `key.pem` and `cert.pem`. It uses ECDSA P-256 with a self-signed certificate that is valid from 2024 to 2074. Every APK is signed with this key, without asking for passwords. The key never leaves your PC.
- Each APK gets two signatures: APK Signature Scheme v1 (`META-INF/MANIFEST.MF`, `META-INF/CERT.SF`, `META-INF/CERT.EC` with a PKCS#7 block) and a v2 signing block placed before the ZIP central directory. Both use SHA-256. This covers Android 7 and newer, and v2 is the one Android 11 and newer expect.
- The log prints the certificate's SHA-256 fingerprint after every build.

> [!WARNING]
> **Keep the `keys` folder safe.** If it is deleted, the key is lost. Later builds then count as a different app, so phones will only accept them after the old app is uninstalled.
>
> A re-signed APK also cannot install as an update over the original app, because the signature differs. Uninstall the original first.

## When it will not start

A windowed Windows program has no console, so an early crash would otherwise look like nothing happened. This app logs every launch:

- The log is `startup.log` next to the exe. If that folder is not writable, it goes to `%APPDATA%\APKSimpleCompiler\startup.log`, and then to `%TEMP%\apk-simple-compiler-startup.log`.
- Each line has a timestamp in seconds from program start. On a panic the log records the panic message, the source file and line, and a backtrace.
- If the window cannot be created, a message box shows the reason and the path of the log.
- The previous launch's log is renamed to `startup.prev.log`.

What to do:

1. Open `startup.log`. If the last line is before `App::init called`, the window itself failed to open; the line above it says what failed.
2. Do you need live output? Run `apk-simple-compiler-console.exe` from `cmd` in the same folder. It is the same program with a console, and the log prints there as it happens.
3. Run `apk-simple-compiler-console.exe --diag` for a report without opening a window. It writes `diag.txt` next to the log (and opens it in Notepad) with: Windows version, CPU architecture, exe path, size and bitness, whether the exe folder and app-data folder are writable, the temp folder, the log path, whether the WebView template is embedded, and the files next to the exe.
4. For developers: the environment variable `APKSC_VIEW=0..9` builds only the first N groups of the interface, to find which part fails to draw.

When you report a problem, attach `startup.log` or `diag.txt`.

## Limits, in plain words

- No decompiling. `.dex` files and compiled XML are not edited, except for the one `android:label` value and replaced launcher PNGs.
- No split APKs, and no ZIP64 files (entries of 4 GB or more).
- Icons are swapped at file level only: plain PNGs at standard names under `res/`. Anything else is reported, not guessed.
- No `assets/` folder in the target APK means a warning, not a silently broken result.
- Symbolic links in your files folder are skipped, not followed.
- A damaged or non-ZIP APK stops with an error message; the app does not try to repair it.
- Phone install needs `adb` and a phone with USB debugging on. Everything else works without the Android SDK.

## Build from source

You need stable [Rust](https://rustup.rs/) and nothing else.

- `cargo build --release` builds the windowed exe. Add `--features console` for the console exe.
- New-APK mode needs `resources/template.apk`. The GitHub Actions workflow generates it with the runner's Android SDK (`ci/build-template.ps1`: aapt2, javac, d8) before compiling, and embeds it in the exe through `build.rs`. Without that file, a local build embeds an empty placeholder and new-APK mode reports that it is unavailable; edit mode still works.
- Tests: `cargo test --manifest-path core/Cargo.toml`. They check the keystore, signing data and binary XML patching. When `resources/template.apk` exists, a test reads its real manifest, changes the label, and when `apksigner` is present verifies a signed APK with it.

## Inside the app

- **ZIP writer** (`core/src/zipw.rs`): checks every offset and size read from an input APK, so a bad file returns an error instead of a panic, and caps inflation at each entry's declared size. It copies compressed bytes of untouched entries without recompressing, stores `resources.arsc` uncompressed, and aligns stored entries to 4 bytes (4096 for `.so` files), the same rule `zipalign` uses.
- **Binary XML** (`core/src/axml.rs`): parses the string pool, resource map and elements. A label change appends one string, points the `android:label` attribute at it, and re-emits the string pool in UTF-8; all other chunks are copied unchanged.
- **v1 signer** (`core/src/signer.rs`): builds `MANIFEST.MF`, `CERT.SF` and the PKCS#7 SignedData block with its own small DER writer (`core/src/der.rs`).
- **v2 signer** (`core/src/v2.rs`): computes the chunked SHA-256 digest and writes the APK Signing Block.
- **Interface** (`src/main.rs`): iced 0.13 in a single window. `vendor/` holds two small patches to iced so Arabic text input renders correctly.
- **Diagnostics** (`src/diag.rs`): `startup.log`, the panic hook and `--diag`.

## Project layout

| Path | Contents |
| --- | --- |
| `src/main.rs` | The window, the actions, drag and drop, recent projects |
| `src/diag.rs` | Startup log, panic hook, `--diag` report |
| `core/` | APK building, ZIP, binary XML, certificates, v1 and v2 signing |
| `template/` | The WebView app (manifest, Java activity, icons, strings) |
| `ci/build-template.ps1` | Builds `resources/template.apk` with the Android SDK |
| `vendor/` | Two small patches to iced for Arabic text input |
| `.github/workflows/build-windows.yml` | Build, test, smoke test, release |
| `docs/banner.png` | The banner at the top of this file |
| `docs/screenshot.png` | The framed screenshot of the app |
| `docs/shot-modes.png` | Close-up of the mode and folder controls |
| `docs/shot-identity.png` | Close-up of the app name and icon controls |
| `docs/shot-actions.png` | Close-up of the action buttons |

<div align="center">
  <sub>Built for Windows with Rust and iced. Offline by design.</sub>
</div>

# APK Simple Compiler

A Windows app that turns your files (HTML, JSON and anything else) into a complete, signed APK that installs on a phone straight away.

برنامج ويندوز بيحوّل ملفاتك (HTML و JSON وأي حاجة تانية) لملف APK كامل ومُوقَّع بيتثبّت على الموبايل على طول.

Written entirely in Rust with a native GUI, no webview inside the app. It does not need Java or the Android SDK on your PC.

مكتوب بالكامل بـ Rust بواجهة native، من غير أي webview جوه البرنامج، ومش محتاج Java ولا Android SDK على جهازك.

## Run it

شغّل البرنامج.

1. Download `apk-simple-compiler.exe` from the [Releases](../../releases) page.
   نزّل `apk-simple-compiler.exe` من صفحة Releases.

2. Run it. If SmartScreen shows a warning, choose "More info", then "Run anyway". The exe is not signed with a paid certificate.
   شغّله. لو ظهر تحذير SmartScreen اختار "More info" ثم "Run anyway"، لأن الـexe مش موقّع بشهادة مدفوعة.

3. Windows 10 and 11, 64-bit.
   ويندوز 10 و 11، 64-bit.

## The two modes

الوضعان.

### 1. New APK from my files

APK جديد من ملفاتي.

- Choose a folder with your files. It must contain `index.html`, because the app opens it on launch.
  اختار مجلد فيه ملفاتك. لازم يكون فيه `index.html` لأن التطبيق بيفتحه أول ما يشتغل.

- The app packs those files into a ready WebView app and writes `<folder name>-signed.apk`.
  البرنامج بيحط الملفات جوه تطبيق WebView جاهز وبيطلع `<اسم المجلد>-signed.apk`.

- Everything runs offline from inside the file. The INTERNET permission is included in case your files need it.
  كل حاجة بتشتغل أوفلاين من جوه الملف، وصلاحية INTERNET موجودة لو ملفاتك محتاجاها.

- The app name on the phone is fixed in this version: **WebApp**.
  اسم التطبيق على الموبايل ثابت في النسخة دي: **WebApp**.

### 2. Edit an existing APK

تعديل APK موجود.

- Choose an APK you already have, plus a folder with your files.
  اختار ملف APK عندك، ومعه مجلد فيه ملفاتك.

- Your files replace or add entries under `assets/` inside the APK: your `index.html` goes to `assets/index.html`, and a `www` folder in your folder goes to `assets/www/`. The APK is then signed again.
  الملفات بتتبدل أو تتضاف جوه `assets/` في الـAPK: `index.html` بتاعك يروح `assets/index.html`، ومجلد `www` عندك يروح `assets/www/`. وبعدها الـAPK بيتوقّع من جديد.

- The result is `<file name>-resigned.apk`.
  النتيجة: `<اسم الملف>-resigned.apk`.

## Signing

التوقيع.

- On first run the app creates its own signing key and stores it in `%APPDATA%\APKSimpleCompiler\keys`.
  أول مرة، البرنامج بيعمل مفتاح توقيع خاص بيه وبيخزنه في `%APPDATA%\APKSimpleCompiler\keys`.

- Every APK is signed with that same key, with no prompts.
  كل APK بيتوقّع بنفس المفتاح من غير أي أسئلة.

- Both APK Signature Scheme v1 (JAR) and v2 are written, so the APK installs on Android 7 through 15.
  البرنامج بيكتب APK Signature Scheme v1 (JAR) و v2، فالملف بيتثبت على Android 7 لحد 15.

- **Important:** if you delete that folder the key is gone, and any future update to your apps is treated as a different app. You would have to uninstall and install fresh.
  **مهم:** لو مسحت المجلد ده المفتاح بيضيع، وأي تحديث بعدها لتطبيقاتك هيتعامل معاه كتطبيق مختلف، وهتحتاج تمسح التطبيق وتثبّته من الأول.

- A re-signed APK cannot install as an update over the original app because the signature differs. Uninstall the original first, then install.
  ملف APK معدّل مش بيتحدّث فوق التطبيق الأصلي لأن التوقيع مختلف. امسح الأصلي الأول وبعدين ثبّت.

## Limits, stated plainly

الحدود بصراحة.

- The app does not decompile code. Editing `.dex` files or the compiled XML inside an APK is out of scope.
  البرنامج مش بيفكك الكود. تعديل ملفات `.dex` أو الـXML المضغوط جوه أي APK خارج نطاقه.

- If you pick an APK with no `assets/` folder, the app warns you instead of producing a broken file.
  لو اخترت APK مفيهوش مجلد `assets`، البرنامج بيحذّرك بدل ما يطلعلك ملف مكسور.

- Apps that check their own signature (some games and banking apps) may refuse a modified copy. That is the app's own behaviour, not a defect in the file.
  التطبيقات اللي بتفحص توقيعها بنفسها (بعض الألعاب والتطبيقات البنكية) ممكن ترفض النسخة المعدّلة، وده سلوك التطبيق نفسه مش عيب في الملف.

- Split APKs are not supported.
  الـSplit APKs مش مدعومة.

- The environment check in the app (Java, apksigner, zipalign, aapt2) is informational only. The app works fully without them.
  فحص البيئة اللي في البرنامج (Java، apksigner، zipalign، aapt2) معلوماتي بس، والبرنامج شغال بالكامل من غيرهم.

## Build from source

البناء من المصدر.

- You need stable [Rust](https://rustup.rs/) only.
  محتاج Rust stable بس.

- `cargo build --release` produces the exe.
  `cargo build --release` بيطلّع الـexe.

- Wrap mode needs `resources/template.apk`. GitHub Actions builds it from `template/` with the runner's Android SDK (`ci/build-template.ps1`). Without it the app says wrap mode is unavailable in that build.
  وضع "APK جديد" محتاج `resources/template.apk`. الـGitHub Actions بيبنيه من `template/` باستخدام Android SDK الموجود على الـrunner (سكربت `ci/build-template.ps1`)، ومن غيره البرنامج بيقول إن الوضع ده مش متاح في النسخة دي.

- Signature tests: `cargo test --manifest-path core/Cargo.toml`. When `apksigner` is present, the test verifies the signed APK with it for real.
  اختبارات التوقيع: `cargo test --manifest-path core/Cargo.toml`. ولو فيه `apksigner` متثبت، الاختبار بيتأكد من الملف الموقّع بيه فعليًا.

## How it works

كيف بيشتغل.

- Zip rewriting keeps untouched entries' compressed bytes as they are, and aligns STORED entries the way `zipalign` does: 4 bytes, and 4096 for `.so` files.
  إعادة كتابة الـzip بتحافظ على البايتات المضغوطة للمداخل اللي متلمستش، وبتعمل محاذاة للمداخل STORED زي `zipalign`: 4 بايت، و 4096 لملفات `.so`.

- v1 signing writes `META-INF/MANIFEST.MF`, `META-INF/CERT.SF` and a PKCS#7 SignedData block built by hand.
  توقيع v1 بيكتب `META-INF/MANIFEST.MF` و `META-INF/CERT.SF` وبلوك PKCS#7 SignedData مبني يدويًا.

- v2 signing inserts an APK Signing Block before the central directory, with ECDSA P-256 and SHA-256.
  توقيع v2 بيحط APK Signing Block قبل الـcentral directory، بـECDSA P-256 و SHA-256.

- The WebView template loads `assets/www/index.html` with JavaScript and DOM storage enabled.
  قالب الـWebView بيفتح `assets/www/index.html` والـJavaScript والـDOM storage مفعّلين.

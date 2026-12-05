# مُجمِّع APK البسيط (APK Simple Compiler)

برنامج ويندوز بواجهة عربية بيحوّل ملفاتك (HTML و JSON وغيرها) لملف **APK كامل ومُوقَّع** يتثبّت على الموبايل على طول.

مكتوب كله بلغة Rust (واجهة native من غير أي متصفح جوّاه)، ومش محتاج Java ولا Android SDK على جهازك.

## التشغيل

1. نزّل `apk-simple-compiler.exe` من صفحة [Releases](../../releases).
2. شغّله. لو ويندوز طلّب SmartScreen، اختار "More info" ثم "Run anyway" (الملف مش موقّع بشهادة مدفوعة).
3. يشتغل على ويندوز 10 و 11 (64-bit).

## الوضعان

### 1. APK جديد من ملفاتي

- تختار مجلد فيه ملفاتك. **لازم يكون فيه `index.html`** لأن التطبيق بيفتحها أول ما يشتغل.
- البرنامج بيلف الملفات جوه تطبيق WebView جاهز وبيطلعلك `<اسم المجلد>-signed.apk`.
- كل حاجة بتشتغل أوفلاين من جوه الملف نفسه، وفيه صلاحية إنترنت لو ملفاتك محتاجاها.
- اسم التطبيق على الموبايل ثابت في النسخة دي: **WebApp**.

### 2. تعديل APK موجود

- تختار ملف APK عندك + مجلد ملفاتك.
- الملفات بتتبدل أو تتضاف جوه `assets/` في الـAPK (يعني `index.html` عندك يروح مكان `assets/index.html` جواه، ولو عندك مجلد `www` جوه المجلد بتاعك يروح `assets/www/`), وبعدين الـAPK بيتوقّع من جديد.
- النتيجة: `<اسم الملف>-resigned.apk`.

## التوقيع

- البرنامج بيعمل مفتاح توقيع خاص بيه أول مرة، وبيسجّله في:
  `%APPDATA%\APKSimpleCompiler\keys`
- كل APK بيتوقّع بنفس المفتاح من غير أي أسئلة.
- **مهم:** لو مسحت المجلد ده، المفتاح ضاع، وأي تحديث جديد لتطبيقاتك هيتعامل معاه كتطبيق مختلف (هتحتاج تمسح التطبيق وتثبّته من الأول).
- ملف APK معدّل مش بيتحدّث فوق التطبيق الأصلي بتوقيع مختلف؛ امسح الأصلي الأول وبعدين ثبّت.

## الحدود بصراحة

- البرنامج **مش بيفكك الكود**: تعديل ملفات `.dex` أو الـXML المضغوط جوه أي APK خارج نطاقه. لو اخترت APK مفيهوش مجلد `assets`، البرنامج هيحذّرك بدل ما يطلعلك ملف مكسور.
- التطبيقات اللي بتفحص توقيعها بنفسها (بعض الألعاب والتطبيقات البنكية) ممكن ترفض النسخة المعدّلة، وده سلوك التطبيق نفسه مش عيب في الملف.
- الـSplit APKs (الملفات المقسّمة) مش مدعومة.
- فحص البيئة اللي في البرنامج (Java / apksigner / zipalign / aapt2) معلوماتي بس؛ البرنامج شغال بالكامل من غيرهم.

## البناء من المصدر

- محتاج [Rust](https://rustup.rs/) stable بس.
- `cargo build --release` هيطلّع الـexe. وضع "APK جديد" محتاج `resources/template.apk`؛ البناء على GitHub Actions بيبنيه تلقائيًا من `template/` باستخدام Android SDK (سكربت `ci/build-template.ps1`)، ومن غيره البرنامج هيقولك إن الوضع ده مش متاح في النسخة دي.
- اختبارات التوقيع: `cargo test --manifest-path core/Cargo.toml` (ولو فيه apksigner متثبت، بيتأكد من الملف الموقّع بيه فعليًا).

## English (short)

Windows app that turns HTML/JSON files into a complete signed APK, or swaps assets inside an existing APK and re-signs it. Pure Rust, native GUI (iced), no Java or Android SDK required on the PC. v1 (JAR) signing is implemented in Rust; the app manages its own key under `%APPDATA%\APKSimpleCompiler\keys`. It does not decompile dex or binary XML, does not support split APKs, and a re-signed APK cannot install as an update over the original signature. The WebView template for wrap mode is built in CI (`ci/build-template.ps1`) from `template/` with the runner's Android SDK and embedded into the exe.

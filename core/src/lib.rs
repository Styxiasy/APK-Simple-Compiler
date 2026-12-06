//! apkcore: rebuild and v1/v2-sign APKs on any desktop, with no Java or
//! Android SDK required. Used by the APK Simple Compiler desktop app.
//! مكتبة apkcore: إعادة بناء ملفات APK وتوقيعها بنظامي v1 و v2 على أي جهاز
//! سطح مكتب، دون الحاجة إلى Java أو Android SDK. يستخدمها تطبيق مُجمِّع APK البسيط.

pub mod apk;
pub mod apkmeta;
pub mod axml;
pub mod der;
pub mod signer;
pub mod v2;
pub mod zipw;

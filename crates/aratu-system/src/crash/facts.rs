//! Which version of the app is it, with which update, and on which system.

use std::sync::OnceLock;

#[cfg(target_os = "android")]
use aratu_android::{locale::property, text_of, with_context};
#[cfg(target_os = "android")]
use jni::{jni_sig, jni_str, objects::JValue};
#[cfg(target_vendor = "apple")]
use objc2_foundation::{NSBundle, NSProcessInfo, NSString};

#[cfg(target_os = "android")]
use super::java::{long, object, text};

pub(super) struct Facts {
    pub(super) version: String,
    pub(super) system: String,
}

pub(super) fn facts() -> &'static Facts {
    static FACTS: OnceLock<Facts> = OnceLock::new();
    FACTS.get_or_init(|| Facts {
        version: version().unwrap_or_else(|| "no version".into()),
        system: system(),
    })
}

#[cfg(feature = "updates")]
pub(super) fn update() -> Option<u32> {
    let running = aratu_updates::Running::of_this_process();
    running.map(|update| update.number)
}

#[cfg(not(feature = "updates"))]
pub(super) fn update() -> Option<u32> {
    None
}

pub(super) fn with_update(version: &str, update: Option<u32>) -> String {
    match update {
        Some(number) => format!("{version}, update {number}"),
        None => version.to_owned(),
    }
}

#[cfg(target_vendor = "apple")]
fn version() -> Option<String> {
    let app = NSBundle::mainBundle();
    let told = |key| {
        let value = app.objectForInfoDictionaryKey(&NSString::from_str(key))?;
        Some(value.downcast::<NSString>().ok()?.to_string())
    };
    let version = told("CFBundleShortVersionString")?;
    Some(format!("{version} ({})", told("CFBundleVersion")?))
}

#[cfg(target_vendor = "apple")]
fn system() -> String {
    let version = NSProcessInfo::processInfo().operatingSystemVersion();
    let name = if cfg!(target_os = "ios") {
        "iOS"
    } else {
        "macOS"
    };
    let (major, minor) = (version.majorVersion, version.minorVersion);
    match version.patchVersion {
        0 => format!("{name} {major}.{minor}"),
        patch => format!("{name} {major}.{minor}.{patch}"),
    }
}

#[cfg(target_os = "android")]
fn version() -> Option<String> {
    with_context(|env, context| {
        let ask = jni_str!("getPackageManager");
        let signature = jni_sig!("()Landroid/content/pm/PackageManager;");
        let packages = object(env, context, ask, signature, &[])?;
        let name = text(env, context, jni_str!("getPackageName"))?;
        let name = env.new_string(name)?;
        let which = [JValue::Object(&name), JValue::Int(0)];
        let signature = jni_sig!("(Ljava/lang/String;I)Landroid/content/pm/PackageInfo;");
        let app = object(
            env,
            &packages,
            jni_str!("getPackageInfo"),
            signature,
            &which,
        )?;
        let field = jni_sig!("Ljava/lang/String;");
        let version = env.get_field(&app, jni_str!("versionName"), field)?.l()?;
        let version = text_of(env, &version)?.unwrap_or_default();
        let build = long(env, &app, jni_str!("getLongVersionCode"))?;
        Ok(format!("{version} ({build})"))
    })
}

#[cfg(target_os = "android")]
fn system() -> String {
    format!(
        "Android {}",
        property(c"ro.build.version.release").unwrap_or_default()
    )
}

#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
fn version() -> Option<String> {
    None
}

#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
fn system() -> String {
    std::env::consts::OS.into()
}

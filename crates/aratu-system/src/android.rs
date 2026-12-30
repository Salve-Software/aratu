//! The classes of `dev.aratu.system`.

use std::path::{Path, PathBuf};

use aratu_android::{
    callback, kept_ask, load_class, run_on_main_thread, text_array, text_of, with_activity,
    with_class, with_context,
};
use aratu_ui::{KeptAsk, ReplySender};
use jni::objects::{JObject, JObjectArray, JString, JValue};
use jni::strings::JNIStr;
use jni::{Env, errors, jni_sig, jni_str};

use crate::appointments::{Appointment, Span};
use crate::{Contact, files};

const SERVICES: &JNIStr = jni_str!("dev/aratu/system/SystemServices");
const SECRET_STORE: &JNIStr = jni_str!("dev.aratu.system.SecretStore");
const PHOTO_PICKER: &JNIStr = jni_str!("dev/aratu/system/PhotoPicker");
const CONTACT_PICKER: &JNIStr = jni_str!("dev/aratu/system/ContactPicker");
const DOCUMENTS: &JNIStr = jni_str!("dev/aratu/system/Documents");
const PHOTOS: &JNIStr = jni_str!("dev/aratu/system/Photos");

pub(crate) fn open_url(url: &str, sender: ReplySender<bool>) {
    open(jni_str!("openUrl"), url, sender);
}

pub(crate) fn open_file(path: &Path, sender: ReplySender<bool>) {
    open(jni_str!("openFile"), &path.to_string_lossy(), sender);
}

fn open(method: &'static JNIStr, what: &str, sender: ReplySender<bool>) {
    let what = what.to_owned();
    run_on_main_thread(move |env, activity| {
        let services = env.find_class(SERVICES)?;
        let what = env.new_string(what)?;
        let signature = jni_sig!("(Landroid/app/Activity;Ljava/lang/String;)Z");
        let arguments = [JValue::Object(activity), JValue::Object(&what)];
        let is_open = env.call_static_method(services, method, signature, &arguments)?;
        sender.send(is_open.z()?);
        Ok(())
    });
}

pub(crate) fn can_open_url(url: &str) -> bool {
    let can_open = with_activity(|env, activity| {
        let services = load_class(env, activity, jni_str!("dev.aratu.system.SystemServices"))?;
        let url = env.new_string(url)?;
        let signature = jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Z");
        let arguments = [JValue::Object(activity), JValue::Object(&url)];
        let method = jni_str!("canOpenUrl");
        env.call_static_method(services, method, signature, &arguments)?
            .z()
    });
    can_open.unwrap_or(false)
}

pub(crate) fn open_settings() {
    aratu_android::open_settings();
}

pub(crate) fn keep_awake(is_on: bool) {
    run_on_main_thread(move |env, activity| {
        let services = env.find_class(SERVICES)?;
        let signature = jni_sig!("(Landroid/app/Activity;Z)V");
        let arguments = [JValue::Object(activity), JValue::Bool(is_on)];
        env.call_static_method(services, jni_str!("keepAwake"), signature, &arguments)?;
        Ok(())
    });
}

pub(crate) fn share_text(text: &str) {
    call(jni_str!("shareText"), text);
}

pub(crate) fn share_file(path: &Path) {
    call(jni_str!("shareFile"), &path.to_string_lossy());
}

pub(crate) fn request_review() {
    run_on_main_thread(|env, activity| {
        let services = env.find_class(SERVICES)?;
        let signature = jni_sig!("(Landroid/app/Activity;)V");
        let arguments = [JValue::Object(activity)];
        env.call_static_method(services, jni_str!("openStorePage"), signature, &arguments)?;
        Ok(())
    });
}

pub(crate) fn copy(text: &str) {
    call(jni_str!("copy"), text);
}

pub(crate) fn copy_image(path: &Path) {
    call(jni_str!("copyFile"), &path.to_string_lossy());
}

fn call(method: &'static JNIStr, argument: &str) {
    let argument = argument.to_owned();
    run_on_main_thread(move |env, activity| {
        let services = env.find_class(SERVICES)?;
        let argument = env.new_string(argument)?;
        let signature = jni_sig!("(Landroid/app/Activity;Ljava/lang/String;)V");
        let arguments = [JValue::Object(activity), JValue::Object(&argument)];
        env.call_static_method(services, method, signature, &arguments)?;
        Ok(())
    });
}

pub(crate) fn read_secret(key: &str) -> Result<Option<String>, String> {
    let told = with_class(SECRET_STORE, |env, store, context| {
        let key = env.new_string(key)?;
        let signature =
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;)[Ljava/lang/String;");
        let arguments = [JValue::Object(context), JValue::Object(&key)];
        let told = env.call_static_method(store, jni_str!("read"), signature, &arguments)?;
        let told = env.cast_local::<JObjectArray<JString>>(told.l()?)?;
        let (value, problem) = (told.get_element(env, 0)?, told.get_element(env, 1)?);
        Ok((text_of(env, &value)?, text_of(env, &problem)?))
    });
    let (value, problem) = told.ok_or("Java did not answer")?;
    problem.map_or(Ok(value), Err)
}

pub(crate) fn write_secret(key: &str, value: Option<&str>) -> Result<(), String> {
    let told = with_class(SECRET_STORE, |env, store, context| {
        let key = env.new_string(key)?;
        let value = match value {
            Some(value) => env.new_string(value)?.into(),
            None => JObject::null(),
        };
        let signature = jni_sig!(
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"
        );
        let arguments = [
            JValue::Object(context),
            JValue::Object(&key),
            JValue::Object(&value),
        ];
        let told = env.call_static_method(store, jni_str!("write"), signature, &arguments)?;
        text_of(env, &told.l()?)
    });
    let problem = told.ok_or("Java did not answer")?;
    problem.map_or(Ok(()), Err)
}

pub(crate) fn paste(sender: ReplySender<Option<String>>) {
    run_on_main_thread(move |env, activity| {
        let services = env.find_class(SERVICES)?;
        let signature = jni_sig!("(Landroid/app/Activity;)Ljava/lang/String;");
        let arguments = [JValue::Object(activity)];
        let text = env.call_static_method(services, jni_str!("paste"), signature, &arguments)?;
        sender.send(text_of(env, &text.l()?)?);
        Ok(())
    });
}

pub(crate) fn pick_photos(limit: usize, sender: ReplySender<Vec<PathBuf>>) {
    let ask = KeptAsk::current();
    run_on_main_thread(move |env, activity| {
        let on_picked = callback(env, |env, paths| {
            sender.send(to_paths(env, paths)?);
            Ok(())
        })?;
        let ask = kept_ask(env, ask.as_ref().map(KeptAsk::parts))?;
        let picker = env.find_class(PHOTO_PICKER)?;
        let signature =
            jni_sig!("(Landroid/app/Activity;ILdev/aratu/KeptAsk;Ljava/util/function/Consumer;)V");
        let arguments = [
            JValue::Object(activity),
            JValue::Int(i32::try_from(limit).unwrap_or(i32::MAX)),
            JValue::Object(&ask),
            JValue::Object(&on_picked),
        ];
        env.call_static_method(picker, jni_str!("pick"), signature, &arguments)?;
        Ok(())
    });
}

pub(crate) fn pick_files(kinds: &[&str], are_several: bool, sender: ReplySender<Vec<PathBuf>>) {
    let kinds: Vec<String> = kinds.iter().map(ToString::to_string).collect();
    let folder = files::directory().to_string_lossy().into_owned();
    let ask = KeptAsk::current();
    run_on_main_thread(move |env, activity| {
        let on_picked = callback(env, |env, paths| {
            sender.send(to_paths(env, paths)?);
            Ok(())
        })?;
        let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
        let (kinds, folder) = (text_array(env, &kinds)?, env.new_string(folder)?);
        let ask = kept_ask(env, ask.as_ref().map(KeptAsk::parts))?;
        let documents = env.find_class(DOCUMENTS)?;
        let signature = jni_sig!(
            "(Landroid/app/Activity;[Ljava/lang/String;ZLjava/lang/String;Ldev/aratu/KeptAsk;Ljava/util/function/Consumer;)V"
        );
        let arguments = [
            JValue::Object(activity),
            JValue::Object(&kinds),
            JValue::Bool(are_several),
            JValue::Object(&folder),
            JValue::Object(&ask),
            JValue::Object(&on_picked),
        ];
        env.call_static_method(documents, jni_str!("pick"), signature, &arguments)?;
        Ok(())
    });
}

pub(crate) fn pick_contacts(are_several: bool, sender: ReplySender<Vec<Contact>>) {
    let ask = KeptAsk::current();
    run_on_main_thread(move |env, activity| {
        let on_picked = callback(env, |env, told| {
            let told = text_of(env, told)?.unwrap_or_default();
            sender.send(serde_json::from_str(&told).unwrap_or_default());
            Ok(())
        })?;
        let ask = kept_ask(env, ask.as_ref().map(KeptAsk::parts))?;
        let picker = env.find_class(CONTACT_PICKER)?;
        let signature =
            jni_sig!("(Landroid/app/Activity;ZLdev/aratu/KeptAsk;Ljava/util/function/Consumer;)V");
        let arguments = [
            JValue::Object(activity),
            JValue::Bool(are_several),
            JValue::Object(&ask),
            JValue::Object(&on_picked),
        ];
        env.call_static_method(picker, jni_str!("pick"), signature, &arguments)?;
        Ok(())
    });
}

pub(crate) fn add_to_calendar(appointment: &Appointment, sender: ReplySender<bool>) {
    let Appointment {
        title,
        place,
        notes,
        time,
    } = appointment.clone();
    let ask = KeptAsk::current();
    run_on_main_thread(move |env, activity| {
        let on_done = callback(env, |env, is_shown| {
            let is_shown =
                env.call_method(is_shown, jni_str!("booleanValue"), jni_sig!("()Z"), &[])?;
            sender.send(is_shown.z()?);
            Ok(())
        })?;
        let services = env.find_class(SERVICES)?;
        let texts = text_array(env, &[title, place, notes])?;
        let times = env.new_long_array(2)?;
        times.set_region(env, 0, &time.unix_millis())?;
        let signature = jni_sig!(
            "(Landroid/app/Activity;[Ljava/lang/String;[JZLdev/aratu/KeptAsk;Ljava/util/function/Consumer;)V"
        );
        let ask = kept_ask(env, ask.as_ref().map(KeptAsk::parts))?;
        let arguments = [
            JValue::Object(activity),
            JValue::Object(&texts),
            JValue::Object(&times),
            JValue::Bool(matches!(time, Span::Days(..))),
            JValue::Object(&ask),
            JValue::Object(&on_done),
        ];
        env.call_static_method(services, jni_str!("addToCalendar"), signature, &arguments)?;
        Ok(())
    });
}

pub(crate) fn save_file(path: &Path, sender: ReplySender<bool>) {
    let (path, ask) = (path.to_string_lossy().into_owned(), KeptAsk::current());
    run_on_main_thread(move |env, activity| {
        let (on_saved, path) = (told_whether_saved(env, sender)?, env.new_string(path)?);
        let ask = kept_ask(env, ask.as_ref().map(KeptAsk::parts))?;
        let documents = env.find_class(DOCUMENTS)?;
        let signature = jni_sig!(
            "(Landroid/app/Activity;Ljava/lang/String;Ldev/aratu/KeptAsk;Ljava/util/function/Consumer;)V"
        );
        let arguments = [
            JValue::Object(activity),
            JValue::Object(&path),
            JValue::Object(&ask),
            JValue::Object(&on_saved),
        ];
        env.call_static_method(documents, jni_str!("save"), signature, &arguments)?;
        Ok(())
    });
}

pub(crate) fn save_to_photos(path: &Path, sender: ReplySender<bool>) {
    let path = path.to_string_lossy().into_owned();
    run_on_main_thread(move |env, activity| {
        let (on_saved, path) = (told_whether_saved(env, sender)?, env.new_string(path)?);
        let photos = env.find_class(PHOTOS)?;
        let signature =
            jni_sig!("(Landroid/app/Activity;Ljava/lang/String;Ljava/util/function/Consumer;)V");
        let arguments = [
            JValue::Object(activity),
            JValue::Object(&path),
            JValue::Object(&on_saved),
        ];
        env.call_static_method(photos, jni_str!("save"), signature, &arguments)?;
        Ok(())
    });
}

fn told_whether_saved<'local>(
    env: &mut Env<'local>,
    sender: ReplySender<bool>,
) -> errors::Result<JObject<'local>> {
    callback(env, |_, place| {
        sender.send(!place.is_null());
        Ok(())
    })
}

fn to_paths(env: &mut Env, paths: &JObject) -> errors::Result<Vec<PathBuf>> {
    let paths = env.new_local_ref(paths)?;
    let paths = env.cast_local::<JObjectArray<JString>>(paths)?;
    let count = paths.len(env)?;
    let path_at = |index| Ok(paths.get_element(env, index)?.try_to_string(env)?.into());
    (0..count).map(path_at).collect()
}

pub(crate) fn data_directory() -> PathBuf {
    own_directory(jni_str!("getFilesDir"))
}

pub(crate) fn cache_directory() -> PathBuf {
    own_directory(jni_str!("getCacheDir"))
}

pub(crate) fn local_directory() -> PathBuf {
    own_directory(jni_str!("getNoBackupFilesDir"))
}

// Those of the app are full of its own files, if another app is around this one.
fn own_directory(getter: &'static JNIStr) -> PathBuf {
    let directory = directory(getter);
    if cfg!(feature = "hosted") {
        directory.join("aratu")
    } else {
        directory
    }
}

fn directory(getter: &'static JNIStr) -> PathBuf {
    let path = with_context(|env, context| {
        let file = env
            .call_method(context, getter, jni_sig!("()Ljava/io/File;"), &[])?
            .l()?;
        let signature = jni_sig!("()Ljava/lang/String;");
        let path = env
            .call_method(&file, jni_str!("getPath"), signature, &[])?
            .l()?;
        text_of(env, &path)
    });
    path.flatten()
        .map_or_else(std::env::temp_dir, PathBuf::from)
}

//! How days and numbers are written in the language and region of the user, or in those of a tag.

use std::ffi::CStr;
use std::sync::OnceLock;

use jni::objects::{JClass, JObject, JObjectArray, JString, JValue};
use jni::{Env, NativeMethod, jni_sig, jni_str, native_method};

use crate::activity::{NativeClass, load_class, with_activity};

type Answer<T> = Result<T, jni::errors::Error>;

static CLOCKS: NativeClass = NativeClass::new(jni_str!("dev.aratu.ClockMonitor"), || {
    const NATIVES: [NativeMethod; 1] = [native_method! { static fn changed() }];
    &NATIVES
});
static TELL_OF_CLOCKS: OnceLock<fn()> = OnceLock::new();

/// Returns the tags of the languages that the user reads, the first one first.
pub fn tags_of_user() -> Option<Vec<String>> {
    with_activity(|env, activity| {
        let class = load_class(env, activity, jni_str!("dev.aratu.LocaleInfo"))?;
        let languages = env.call_static_method(
            &class,
            jni_str!("languages"),
            jni_sig!("(Landroid/content/Context;)[Ljava/lang/String;"),
            &[JValue::Object(activity)],
        )?;
        texts(env, languages.l()?)
    })
}

/// Returns the name of the time zone of the user, from where the C library has it too.
pub fn time_zone() -> Option<String> {
    property(c"persist.sys.timezone")
}

/// Tells each time that the clock or the time zone is set, on a thread of the system.
pub fn watch_clocks(tell: fn()) {
    TELL_OF_CLOCKS.get_or_init(|| tell);
    CLOCKS.with_context(|env, class, context| {
        let start = jni_sig!("(Landroid/content/Context;)V");
        env.call_static_method(class, jni_str!("start"), start, &[JValue::Object(context)])?;
        Ok(())
    });
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]
fn changed<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    if let Some(tell) = TELL_OF_CLOCKS.get() {
        tell();
    }
    Ok(())
}

/// Returns a property of the system, such as `ro.build.version.release`.
#[expect(unsafe_code, reason = "the C library has the properties of the system")]
pub fn property(name: &CStr) -> Option<String> {
    let mut value = [0_u8; libc::PROP_VALUE_MAX as usize];
    // SAFETY: both texts are valid during the call, and no property is longer than the second one.
    let length = unsafe { libc::__system_property_get(name.as_ptr(), value.as_mut_ptr().cast()) };
    let value = value.get(..usize::try_from(length).ok()?)?;
    (!value.is_empty()).then(|| String::from_utf8_lossy(value).into_owned())
}

/// Returns the language tag, the months and the days from Monday; the first day of a week, where
/// Monday is 0; and whether the clock has 24 hours. They are those of the user if no tag is given.
pub fn read(tag: Option<&str>) -> Option<(Vec<String>, u8, bool)> {
    with_locale(tag, |env, class, activity, locale| {
        let words = env.call_static_method(
            class,
            jni_str!("words"),
            jni_sig!("(Ljava/util/Locale;)[Ljava/lang/String;"),
            &[JValue::Object(locale)],
        )?;
        let words = texts(env, words.l()?)?;
        let first = env.call_static_method(
            class,
            jni_str!("firstWeekday"),
            jni_sig!("(Ljava/util/Locale;)I"),
            &[JValue::Object(locale)],
        )?;
        let uses_24_hours = env.call_static_method(
            class,
            jni_str!("uses24Hours"),
            jni_sig!("(Landroid/content/Context;)Z"),
            &[JValue::Object(activity)],
        )?;
        Ok((words, first.i()? as u8, uses_24_hours.z()?))
    })
}

/// Returns the order in which some parts of a day are written, and what is between them, as `d MMM y` for
/// `yMMMd`.
pub fn date_pattern(parts: &str, tag: Option<&str>) -> Option<String> {
    with_locale(tag, |env, class, _, locale| {
        let parts = env.new_string(parts)?;
        let arguments = [JValue::Object(&parts), JValue::Object(locale)];
        let signature = jni_sig!("(Ljava/lang/String;Ljava/util/Locale;)Ljava/lang/String;");
        let pattern =
            env.call_static_method(class, jni_str!("datePattern"), signature, &arguments)?;
        text(env, pattern.l()?)
    })
}

/// Returns the twelve names that `MMMM` or another part has, the seven from Monday, or both halves of a
/// day.
pub fn date_names(part: &str, tag: Option<&str>) -> Option<Vec<String>> {
    with_locale(tag, |env, class, _, locale| {
        let part = env.new_string(part)?;
        let arguments = [JValue::Object(&part), JValue::Object(locale)];
        let signature = jni_sig!("(Ljava/lang/String;Ljava/util/Locale;)[Ljava/lang/String;");
        let names = env.call_static_method(class, jni_str!("dateNames"), signature, &arguments)?;
        texts(env, names.l()?)
    })
}

/// Writes a number, a percentage if `unit` is `%`, or money in the currency that it names. A currency has
/// decimals of its own if none are given.
pub fn number(value: f64, decimals: Option<u8>, unit: &str, tag: Option<&str>) -> Option<String> {
    with_locale(tag, |env, class, _, locale| {
        let unit = env.new_string(unit)?;
        let arguments = [
            JValue::Double(value),
            JValue::Int(decimals.map_or(-1, i32::from)),
            JValue::Object(&unit),
            JValue::Object(locale),
        ];
        let signature = jni_sig!("(DILjava/lang/String;Ljava/util/Locale;)Ljava/lang/String;");
        let number = env.call_static_method(class, jni_str!("number"), signature, &arguments)?;
        text(env, number.l()?)
    })
}

/// Writes how far another moment is, as "3 minutes ago" for -3 of a `minute`, or "Yesterday".
pub fn relative_time(count: i32, unit: &str, tag: Option<&str>) -> Option<String> {
    with_locale(tag, |env, class, _, locale| {
        let unit = env.new_string(unit)?;
        let arguments = [
            JValue::Int(count),
            JValue::Object(&unit),
            JValue::Object(locale),
        ];
        let signature = jni_sig!("(ILjava/lang/String;Ljava/util/Locale;)Ljava/lang/String;");
        let written =
            env.call_static_method(class, jni_str!("relativeTime"), signature, &arguments)?;
        text(env, written.l()?)
    })
}

fn with_locale<T>(
    tag: Option<&str>,
    ask: impl FnOnce(&mut Env<'_>, &JClass<'_>, &JObject<'_>, &JObject<'_>) -> Answer<T>,
) -> Option<T> {
    with_activity(|env, activity| {
        let class = load_class(env, activity, jni_str!("dev.aratu.LocaleInfo"))?;
        let tag = match tag {
            Some(tag) => JObject::from(env.new_string(tag)?),
            None => JObject::null(),
        };
        let arguments = [JValue::Object(activity), JValue::Object(&tag)];
        let locale = env.call_static_method(
            &class,
            jni_str!("localeOf"),
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Ljava/util/Locale;"),
            &arguments,
        )?;
        ask(env, &class, activity, &locale.l()?)
    })
}

fn text(env: &mut Env<'_>, text: JObject<'_>) -> Answer<String> {
    env.cast_local::<JString>(text)?.try_to_string(env)
}

fn texts(env: &mut Env<'_>, array: JObject<'_>) -> Answer<Vec<String>> {
    let array = env.cast_local::<JObjectArray<JString>>(array)?;
    let mut texts = Vec::new();
    for index in 0..array.len(env)? {
        texts.push(array.get_element(env, index)?.try_to_string(env)?);
    }
    Ok(texts)
}

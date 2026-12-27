//! How dates are written in the language and region of the user.

use jni::objects::{JObject, JObjectArray, JString, JValue};
use jni::{Env, jni_sig, jni_str};

use crate::activity::{load_class, with_activity};

/// Returns the tags of the languages that the user reads, the first one first.
pub fn languages() -> Option<Vec<String>> {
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

/// Returns the language tag, the months and the days from Monday; the first day of a week, where
/// Monday is 0; and whether the clock has 24 hours. They are those of the user if no tag is given.
pub fn read(tag: Option<&str>) -> Option<(Vec<String>, u8, bool)> {
    with_activity(|env, activity| {
        let class = load_class(env, activity, jni_str!("dev.aratu.LocaleInfo"))?;
        let tag = match tag {
            Some(tag) => JObject::from(env.new_string(tag)?),
            None => JObject::null(),
        };
        let arguments = [JValue::Object(activity), JValue::Object(&tag)];
        let words = env.call_static_method(
            &class,
            jni_str!("words"),
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;)[Ljava/lang/String;"),
            &arguments,
        )?;
        let words = texts(env, words.l()?)?;
        let first = env.call_static_method(
            &class,
            jni_str!("firstWeekday"),
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;)I"),
            &arguments,
        )?;
        let uses_24_hours = env.call_static_method(
            &class,
            jni_str!("uses24Hours"),
            jni_sig!("(Landroid/content/Context;)Z"),
            &arguments[..1],
        )?;
        Ok((words, first.i()? as u8, uses_24_hours.z()?))
    })
}

fn texts(env: &mut Env<'_>, array: JObject<'_>) -> Result<Vec<String>, jni::errors::Error> {
    let array = env.cast_local::<JObjectArray<JString>>(array)?;
    let mut texts = Vec::new();
    for index in 0..array.len(env)? {
        texts.push(array.get_element(env, index)?.try_to_string(env)?);
    }
    Ok(texts)
}

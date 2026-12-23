//! How dates are written in the language and region of the user.

use jni::objects::{JObjectArray, JString, JValue};
use jni::{jni_sig, jni_str};

use crate::activity::{load_class, with_activity};

/// Returns the language tag, the months and the days from Monday; the first day of a week, where
/// Monday is 0; and whether the clock has 24 hours. Returns `None` without an activity.
pub fn read() -> Option<(Vec<String>, u8, bool)> {
    with_activity(|env, activity| {
        let class = load_class(env, activity, jni_str!("dev.aratu.LocaleInfo"))?;
        let context = [JValue::Object(activity)];
        let words = env.call_static_method(
            &class,
            jni_str!("words"),
            jni_sig!("(Landroid/content/Context;)[Ljava/lang/String;"),
            &context,
        )?;
        let words = env.cast_local::<JObjectArray<JString>>(words.l()?)?;
        let mut names = Vec::new();
        for index in 0..words.len(env)? {
            names.push(words.get_element(env, index)?.try_to_string(env)?);
        }
        let first = env.call_static_method(
            &class,
            jni_str!("firstWeekday"),
            jni_sig!("(Landroid/content/Context;)I"),
            &context,
        )?;
        let uses_24_hours = env.call_static_method(
            &class,
            jni_str!("uses24Hours"),
            jni_sig!("(Landroid/content/Context;)Z"),
            &context,
        )?;
        Ok((names, first.i()? as u8, uses_24_hours.z()?))
    })
}

//! Where lines may break and words end in languages written without spaces, by the system's
//! dictionaries.

mod icu;

use aratu_fonts::utf16_to_bytes;
use jni::objects::{JIntArray, JValue};
use jni::{jni_sig, jni_str};

use crate::activity::{load_class, with_activity};

pub(crate) fn line_breaks(text: &str) -> Vec<usize> {
    icu::line_breaks(text).unwrap_or_else(|| find_in_java(text, false))
}

pub(crate) fn word_breaks(text: &str) -> Vec<usize> {
    find_in_java(text, true)
}

fn find_in_java(text: &str, of_words: bool) -> Vec<usize> {
    let breaks = with_activity(|env, activity| {
        let class = load_class(env, activity, jni_str!("dev.aratu.TextBreaks"))?;
        let string = env.new_string(text)?;
        let breaks = env.call_static_method(
            &class,
            jni_str!("find"),
            jni_sig!("(Ljava/lang/String;Z)[I"),
            &[JValue::Object(&string), JValue::Bool(of_words)],
        )?;
        let breaks = env.cast_local::<JIntArray>(breaks.l()?)?;
        let mut units = vec![0; breaks.len(env)?];
        breaks.get_region(env, 0, &mut units)?;
        Ok(units)
    });
    let breaks = breaks.unwrap_or_default().into_iter();
    utf16_to_bytes(text, breaks.map(|at| at as usize))
}

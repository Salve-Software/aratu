//! Widgets of Android.

use aratu::NativeView;
use jni::objects::{JObject, JValue};
use jni::strings::JNIStr;
use jni::{Env, errors, jni_sig, jni_str};

fn widget<'a>(
    env: &mut Env<'a>,
    class: &JNIStr,
    activity: &JObject<'a>,
) -> errors::Result<JObject<'a>> {
    let context = [JValue::Object(activity)];
    env.new_object(class, jni_sig!("(Landroid/content/Context;)V"), &context)
}

pub(crate) fn slider() -> NativeView {
    NativeView::new(|env, activity| widget(env, jni_str!("android/widget/SeekBar"), activity))
}

pub(crate) fn label(text: &'static str) -> NativeView {
    NativeView::new(move |env, activity| {
        let label = widget(env, jni_str!("android/widget/TextView"), activity)?;
        let text = env.new_string(text)?;
        env.call_method(
            &label,
            jni_str!("setText"),
            jni_sig!("(Ljava/lang/CharSequence;)V"),
            &[JValue::Object(&text)],
        )?;
        Ok(label)
    })
}

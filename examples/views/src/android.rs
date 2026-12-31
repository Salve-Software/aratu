//! Widgets of Android.

use aratu::NativeView;
use jni::objects::{JObject, JObjectArray, JString, JValue};
use jni::strings::JNIStr;
use jni::{Env, errors, jni_sig, jni_str};

const LAYOUT_OF_CHOICE: i32 = 0x0109_0008;
const LAYOUT_OF_OPTION: i32 = 0x0109_0009;

fn widget<'a>(
    env: &mut Env<'a>,
    class: &JNIStr,
    activity: &JObject<'a>,
) -> errors::Result<JObject<'a>> {
    let context = [JValue::Object(activity)];
    env.new_object(class, jni_sig!("(Landroid/content/Context;)V"), &context)
}

fn widget_with<'a>(
    env: &mut Env<'a>,
    class: &JNIStr,
    activity: &JObject<'a>,
    setter: &JNIStr,
    text: &str,
) -> errors::Result<JObject<'a>> {
    let made = widget(env, class, activity)?;
    let text = env.new_string(text)?;
    let signature = jni_sig!("(Ljava/lang/CharSequence;)V");
    env.call_method(&made, setter, signature, &[JValue::Object(&text)])?;
    Ok(made)
}

pub(crate) fn slider() -> NativeView {
    NativeView::new(|env, activity| widget(env, jni_str!("android/widget/SeekBar"), activity))
}

pub(crate) fn label(text: &'static str) -> NativeView {
    NativeView::new(move |env, activity| {
        let class = jni_str!("android/widget/TextView");
        widget_with(env, class, activity, jni_str!("setText"), text)
    })
}

pub(crate) fn field(hint: &'static str) -> NativeView {
    NativeView::new(move |env, activity| {
        let class = jni_str!("android/widget/EditText");
        let field = widget_with(env, class, activity, jni_str!("setHint"), hint)?;
        env.call_method(&field, jni_str!("setSingleLine"), jni_sig!("()V"), &[])?;
        Ok(field)
    })
}

pub(crate) fn menu(options: &'static [&'static str]) -> NativeView {
    NativeView::new(move |env, activity| {
        let texts = JObjectArray::<JString>::new(env, options.len(), JString::null())?;
        for (at, option) in options.iter().enumerate() {
            let text = env.new_string(option)?;
            texts.set_element(env, at, &text)?;
        }
        let adapter = env.new_object(
            jni_str!("android/widget/ArrayAdapter"),
            jni_sig!("(Landroid/content/Context;I[Ljava/lang/Object;)V"),
            &[activity.into(), LAYOUT_OF_CHOICE.into(), (&texts).into()],
        )?;
        env.call_method(
            &adapter,
            jni_str!("setDropDownViewResource"),
            jni_sig!("(I)V"),
            &[LAYOUT_OF_OPTION.into()],
        )?;
        let spinner = widget(env, jni_str!("android/widget/Spinner"), activity)?;
        env.call_method(
            &spinner,
            jni_str!("setAdapter"),
            jni_sig!("(Landroid/widget/SpinnerAdapter;)V"),
            &[JValue::Object(&adapter)],
        )?;
        Ok(spinner)
    })
}

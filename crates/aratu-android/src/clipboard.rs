//! The clipboard, for the fields whose styles only the app knows.

use jni::objects::{JObject, JValue};
use jni::strings::JNIStr;
use jni::{jni_sig, jni_str};

use crate::activity::{load_class, with_activity};
use crate::texts::text_of;

const CLASS: &JNIStr = jni_str!("dev.aratu.Clipboard");

/// Returns the text, if there is one.
pub fn read() -> Option<String> {
    ask(jni_str!("read"))
}

/// Returns the text as HTML, if it has styles.
pub fn read_html() -> Option<String> {
    ask(jni_str!("readHtml"))
}

fn ask(method: &'static JNIStr) -> Option<String> {
    let answer = with_activity(|env, activity| {
        let class = load_class(env, activity, CLASS)?;
        let signature = jni_sig!("(Landroid/content/Context;)Ljava/lang/String;");
        let context = [JValue::Object(activity)];
        let text = env.call_static_method(&class, method, signature, &context)?;
        let text = text.l()?;
        text_of(env, &text)
    });
    answer.flatten()
}

/// Puts a text there, and the same as HTML for who shows its styles.
pub fn write(text: &str, html: Option<&str>) {
    with_activity(|env, activity| {
        let class = load_class(env, activity, CLASS)?;
        let text = env.new_string(text)?;
        let html = match html {
            Some(html) => JObject::from(env.new_string(html)?),
            None => JObject::null(),
        };
        let signature =
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V");
        let told = [activity, &*text, &html].map(JValue::Object);
        env.call_static_method(&class, jni_str!("write"), signature, &told)?;
        Ok(())
    });
}

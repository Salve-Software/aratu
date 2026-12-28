//! Texts for Java, and those that it gives.

use jni::Env;
use jni::objects::{JObject, JObjectArray, JString};

/// Returns what a `String` has, or `None` if there is none.
pub fn text_of(env: &mut Env, text: &JObject) -> jni::errors::Result<Option<String>> {
    if text.is_null() {
        return Ok(None);
    }
    env.as_cast::<JString>(text)?.try_to_string(env).map(Some)
}

/// Returns an array of `String` with these texts.
pub fn text_array<'local>(
    env: &mut Env<'local>,
    texts: &[impl AsRef<str>],
) -> jni::errors::Result<JObjectArray<'local, JString<'local>>> {
    let array = JObjectArray::<JString>::new(env, texts.len(), JString::null())?;
    for (index, text) in texts.iter().enumerate() {
        let text = env.new_string(text.as_ref())?;
        array.set_element(env, index, &text)?;
        env.delete_local_ref(text);
    }
    Ok(array)
}

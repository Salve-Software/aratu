//! Lists of texts for Java.

use jni::Env;
use jni::objects::{JObjectArray, JString};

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

//! Questions to the objects of Android, whose errors are in one place: they are most of the code of a call.

use aratu_android::text_of;
use jni::objects::{JObject, JValue};
use jni::signature::MethodSignature;
use jni::strings::JNIStr;
use jni::{Env, errors, jni_sig};

type Signature = MethodSignature<'static, 'static>;

#[inline(never)]
pub(super) fn object<'local>(
    env: &mut Env<'local>,
    whom: &JObject,
    question: &'static JNIStr,
    signature: Signature,
    with: &[JValue],
) -> errors::Result<JObject<'local>> {
    env.call_method(whom, question, signature, with)?.l()
}

#[inline(never)]
pub(super) fn number(
    env: &mut Env,
    whom: &JObject,
    question: &'static JNIStr,
) -> errors::Result<i32> {
    env.call_method(whom, question, jni_sig!("()I"), &[])?.i()
}

#[inline(never)]
pub(super) fn long(
    env: &mut Env,
    whom: &JObject,
    question: &'static JNIStr,
) -> errors::Result<i64> {
    env.call_method(whom, question, jni_sig!("()J"), &[])?.j()
}

pub(super) fn text(
    env: &mut Env,
    whom: &JObject,
    question: &'static JNIStr,
) -> errors::Result<String> {
    let text = object(env, whom, question, jni_sig!("()Ljava/lang/String;"), &[])?;
    Ok(text_of(env, &text)?.unwrap_or_default())
}

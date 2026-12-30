//! The focus of sound, as Android calls it, and the headphones that are pulled out.

use aratu_android::NativeClass;

use jni::objects::{JClass, JValue};
use jni::sys::jint;
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use crate::session::{News, tell};

// In the order of their numbers in `Session`.
const NEWS: [News; 4] = [
    News::Granted,
    News::Interrupted,
    News::MayGoOn,
    News::Stopped,
];
const NATIVES: [NativeMethod; 1] = [native_method! { static fn told(news: jint) }];

static SESSION: NativeClass = NativeClass::new(jni_str!("dev.aratu.media.Session"), || &NATIVES);

pub(crate) fn ask() {
    call(jni_str!("ask"));
}

pub(crate) fn leave() {
    call(jni_str!("leave"));
}

fn call(method: &jni::strings::JNIStr) {
    SESSION.with(|env, class, activity| {
        let signature = jni_sig!("(Landroid/content/Context;)V");
        env.call_static_method(class, method, signature, &[JValue::Object(activity)])
            .map(drop)
    });
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]
fn told<'local>(_env: &mut Env<'local>, _class: JClass<'local>, news: jint) -> errors::Result<()> {
    let news = usize::try_from(news).ok();
    if let Some(news) = news.and_then(|number| NEWS.get(number)) {
        tell(*news);
    }
    Ok(())
}

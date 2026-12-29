//! The focus of sound, as Android calls it, and the headphones that are pulled out.

use aratu_android::NativeClass;
use std::sync::{Mutex, PoisonError};

use jni::objects::{JClass, JValue};
use jni::sys::jint;
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use crate::session::{News, TellNews};

// In the order of their numbers in `Session`.
const NEWS: [News; 4] = [
    News::Granted,
    News::Interrupted,
    News::MayGoOn,
    News::Stopped,
];
const NATIVES: [NativeMethod; 1] = [native_method! { static fn told(news: jint) }];

static SESSION: NativeClass = NativeClass::new(jni_str!("dev.aratu.media.Session"), || &NATIVES);
static TELL: Mutex<Option<TellNews>> = Mutex::new(None);

pub(crate) fn ask(tell: TellNews) {
    *TELL.lock().unwrap_or_else(PoisonError::into_inner) = Some(tell);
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
    let news = news.and_then(|number| NEWS.get(number));
    let tell = TELL.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some((news, tell)) = news.zip(tell) {
        tell(*news);
    }
    Ok(())
}

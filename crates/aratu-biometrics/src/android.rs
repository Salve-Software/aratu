//! `dev.aratu.biometrics.OwnerQuestion`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aratu_android::{callback, load_class, run_on_main_thread, text_of, with_activity};
use aratu_ui::ReplySender;
use jni::objects::{JObject, JValue};
use jni::refs::Global;
use jni::strings::JNIStr;
use jni::{Env, errors, jni_sig, jni_str};

use crate::{Error, Method};

const OWNER_QUESTION: &JNIStr = jni_str!("dev.aratu.biometrics.OwnerQuestion");
const CANCELLATION: &JNIStr = jni_str!("android/os/CancellationSignal");

pub(crate) struct Question {
    cancellation: Option<Arc<Global<JObject<'static>>>>,
    is_answered: Arc<AtomicBool>,
}

impl Drop for Question {
    fn drop(&mut self) {
        let Some(cancellation) = &self.cancellation else {
            return;
        };
        if !self.is_answered.load(Ordering::Relaxed) {
            with_activity(|env, _| {
                let signature = jni_sig!("()V");
                env.call_method(cancellation.as_ref(), jni_str!("cancel"), signature, &[])
                    .map(drop)
            });
        }
    }
}

pub(crate) fn method() -> Method {
    let method = with_activity(|env, activity| {
        let class = load_class(env, activity, OWNER_QUESTION)?;
        let signature = jni_sig!("(Landroid/content/Context;)Ljava/lang/String;");
        let arguments = [JValue::Object(activity)];
        let method = env.call_static_method(class, jni_str!("method"), signature, &arguments)?;
        text_of(env, &method.l()?)
    });
    match method.flatten().as_deref() {
        Some("face") => Method::Face,
        Some("finger") => Method::Finger,
        Some("code") => Method::Code,
        Some(_) => Method::FaceOrFinger,
        None => Method::Nothing,
    }
}

pub(crate) fn ask(
    reason: &str,
    does_code_count: bool,
    sender: ReplySender<Result<(), Error>>,
) -> Question {
    let cancellation = with_activity(|env, _| {
        let cancellation = env.new_object(CANCELLATION, jni_sig!("()V"), &[])?;
        env.new_global_ref(cancellation).map(Arc::new)
    });
    let is_answered = Arc::new(AtomicBool::new(false));
    if let Some(cancellation) = cancellation.clone() {
        let (reason, is_answered) = (reason.to_owned(), Arc::clone(&is_answered));
        let on_answer = move |env: &mut Env, error: &JObject| {
            is_answered.store(true, Ordering::Relaxed);
            let error = text_of(env, error)?;
            sender.send(error.map_or(Ok(()), |error| Err(error_of(&error))));
            Ok(())
        };
        run_on_main_thread(move |env, activity| {
            show(
                env,
                activity,
                &reason,
                does_code_count,
                &cancellation,
                on_answer,
            )
        });
    }
    Question {
        cancellation,
        is_answered,
    }
}

fn show(
    env: &mut Env,
    activity: &JObject,
    reason: &str,
    does_code_count: bool,
    cancellation: &JObject,
    on_answer: impl FnOnce(&mut Env, &JObject) -> errors::Result<()> + Send + 'static,
) -> errors::Result<()> {
    let on_answer = callback(env, on_answer)?;
    let class = load_class(env, activity, OWNER_QUESTION)?;
    let reason = env.new_string(reason)?;
    let signature = jni_sig!(
        "(Landroid/app/Activity;Ljava/lang/String;ZLandroid/os/CancellationSignal;\
         Ljava/util/function/Consumer;)V"
    );
    let arguments = [
        JValue::Object(activity),
        JValue::Object(&reason),
        JValue::Bool(does_code_count),
        JValue::Object(cancellation),
        JValue::Object(&on_answer),
    ];
    env.call_static_method(class, jni_str!("ask"), signature, &arguments)
        .map(drop)
}

fn error_of(error: &str) -> Error {
    match error {
        "canceled" => Error::Canceled,
        "not set up" => Error::NotSetUp,
        _ => Error::Failed,
    }
}

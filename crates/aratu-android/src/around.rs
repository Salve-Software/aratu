//! What the activity gives the app, and what the app tells it, as JSON.

use std::sync::Arc;

use jni::objects::{JString, JValue};
use jni::{jni_sig, jni_str};

use crate::activity::{callback, run_on_main_thread, with_delegate};

/// Returns what the activity gives the app.
pub fn given() -> Option<String> {
    with_delegate(|env, delegate| {
        let (name, signature) = (jni_str!("givenValue"), jni_sig!("()Ljava/lang/String;"));
        let json = env.call_method(delegate, name, signature, &[])?.l()?;
        if json.is_null() {
            return Ok(None);
        }
        let json = env.cast_local::<JString>(json)?;
        json.try_to_string(env).map(Some)
    })
    .flatten()
}

/// Calls `on_change` on the main thread each time that the activity gives something else.
pub fn follow(on_change: impl Fn() + Send + Sync + 'static) {
    follow_with(Arc::new(on_change));
}

// Java calls a function of Rust once.
fn follow_with(on_change: Arc<dyn Fn() + Send + Sync>) {
    run_on_main_thread(move |env, _activity| {
        let on_given = callback(env, move |_, _| {
            on_change();
            follow_with(on_change);
            Ok(())
        })?;
        with_delegate(|env, delegate| {
            let signature = jni_sig!("(Ljava/util/function/Consumer;)V");
            let on_given = [JValue::Object(&on_given)];
            env.call_method(delegate, jni_str!("followValue"), signature, &on_given)?;
            Ok(())
        });
        Ok(())
    });
}

/// Returns whether another activity is under this one, and is in front once it closes.
#[cfg(feature = "hosted")]
pub fn can_leave() -> bool {
    let is_over_another = with_delegate(|env, delegate| {
        let name = jni_str!("isOverAnother");
        env.call_method(delegate, name, jni_sig!("()Z"), &[])?.z()
    });
    is_over_another == Some(true)
}

/// Closes the activity.
#[cfg(feature = "hosted")]
pub fn leave() {
    with_delegate(|env, delegate| {
        env.call_method(delegate, jni_str!("close"), jni_sig!("()V"), &[])?;
        Ok(())
    });
}

/// Tells the activity something. Returns whether it hears it.
pub fn answer(json: &str) -> bool {
    let is_heard = with_delegate(|env, delegate| {
        let json = env.new_string(json)?;
        let signature = jni_sig!("(Ljava/lang/String;)Z");
        let json = [JValue::Object(&json)];
        env.call_method(delegate, jni_str!("answer"), signature, &json)?
            .z()
    });
    is_heard == Some(true)
}

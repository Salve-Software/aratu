//! Permissions that the user gives while the app runs.

use jni::objects::JValue;
use jni::{jni_sig, jni_str};

use crate::activity::{callback, run_on_main_thread, with_delegate};
use crate::context::with_context;
use crate::texts::text_array;

const GRANTED: i32 = 0;

/// Whether the app has a permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionState {
    /// The system shows its dialog on the next request.
    Undecided,
    Granted,
    /// The system does not ask again.
    Denied,
}

/// Returns the state of permissions that go together, by their names in the manifest.
pub fn permission_state(names: &[&str]) -> PermissionState {
    let state = with_delegate(|env, delegate| {
        let names = text_array(env, names)?;
        let state = env.call_method(
            delegate,
            jni_str!("permissionState"),
            jni_sig!("([Ljava/lang/String;)I"),
            &[JValue::Object(&names)],
        )?;
        state.i()
    });
    match state {
        Some(1) => PermissionState::Granted,
        Some(2) => PermissionState::Denied,
        None if are_granted(names) => PermissionState::Granted,
        _ => PermissionState::Undecided,
    }
}

// Without an activity, which is what tells whether the system would ask.
fn are_granted(names: &[&str]) -> bool {
    let granted = with_context(|env, context| {
        for name in names {
            let name = env.new_string(name)?;
            let signature = jni_sig!("(Ljava/lang/String;)I");
            let check = jni_str!("checkSelfPermission");
            let answer = env.call_method(context, check, signature, &[JValue::Object(&name)])?;
            if answer.i()? != GRANTED {
                return Ok(false);
            }
        }
        Ok(true)
    });
    granted.unwrap_or(false)
}

/// Asks for the permissions that are missing. `on_answer` runs on the main thread.
pub fn request_permissions(
    names: &'static [&'static str],
    on_answer: impl FnOnce() + Send + 'static,
) {
    run_on_main_thread(move |env, _| {
        let names = text_array(env, names)?;
        let on_answer = callback(env, |_, _| {
            on_answer();
            Ok(())
        })?;
        with_delegate(|env, delegate| {
            env.call_method(
                delegate,
                jni_str!("requestPermissions"),
                jni_sig!("([Ljava/lang/String;Ljava/util/function/Consumer;)V"),
                &[JValue::Object(&names), JValue::Object(&on_answer)],
            )?;
            Ok(())
        });
        Ok(())
    });
}

/// Shows the page of the app in the settings of the system.
pub fn open_settings() {
    with_delegate(|env, delegate| {
        env.call_method(delegate, jni_str!("openSettings"), jni_sig!("()V"), &[])?;
        Ok(())
    });
}

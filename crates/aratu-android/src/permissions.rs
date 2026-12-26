//! Permissions that the user gives while the app runs.

use jni::objects::{JObjectArray, JString, JValue};
use jni::{Env, jni_sig, jni_str};

use crate::activity::{callback, run_on_main_thread, with_delegate};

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
        let names = to_array(env, names)?;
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
        _ => PermissionState::Undecided,
    }
}

/// Asks for the permissions that are missing. `on_answer` runs on the main thread.
pub fn request_permissions(
    names: &'static [&'static str],
    on_answer: impl FnOnce() + Send + 'static,
) {
    run_on_main_thread(move |env, _| {
        let names = to_array(env, names)?;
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

fn to_array<'local>(
    env: &mut Env<'local>,
    names: &[&str],
) -> jni::errors::Result<JObjectArray<'local, JString<'local>>> {
    let array = JObjectArray::<JString>::new(env, names.len(), JString::null())?;
    for (index, name) in names.iter().enumerate() {
        let name = env.new_string(name)?;
        array.set_element(env, index, &name)?;
    }
    Ok(array)
}

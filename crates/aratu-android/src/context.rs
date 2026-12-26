//! What other crates for Android need to know of the process.

use jni::objects::JObject;
use jni::{Env, jni_sig, jni_str};

// They ask `ndk-context`, which wants to be told once and keeps the pointers for good.
pub(crate) fn tell_other_crates(env: &mut Env, activity: &JObject) -> jni::errors::Result<()> {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if ONCE.is_completed() {
        return Ok(());
    }
    let signature = jni_sig!("()Landroid/content/Context;");
    let context = env.call_method(activity, jni_str!("getApplicationContext"), signature, &[])?;
    let context = env.new_global_ref(context.l()?)?.into_raw();
    let vm = env.get_java_vm()?.get_raw();
    // SAFETY: both pointers stay valid, since nobody lets go of the reference.
    ONCE.call_once(|| unsafe {
        ndk_context::initialize_android_context(vm.cast(), context.cast());
    });
    Ok(())
}

unsafe extern "C" {
    safe fn android_get_device_api_level() -> std::ffi::c_int;
}

/// Returns the API level of the system.
pub fn sdk_version() -> i32 {
    android_get_device_api_level()
}

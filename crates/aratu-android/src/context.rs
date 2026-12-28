//! What is of the process of an app, and not of one of its activities.

use std::sync::{Once, OnceLock};

use jni::errors::Result;
use jni::objects::{JClassLoader, JObject};
use jni::refs::Global;
use jni::{Env, jni_sig, jni_str};

use crate::activity::attached;
use crate::output;

pub(crate) struct Process {
    pub(crate) context: Global<JObject<'static>>,
    pub(crate) loader: Global<JClassLoader<'static>>,
}

static PROCESS: OnceLock<Process> = OnceLock::new();

pub(crate) fn of_process() -> Option<&'static Process> {
    PROCESS.get()
}

/// Readies the process for work without an activity, as that of a job, by an activity or a service of the app.
pub fn prepare_process(env: &mut Env, component: &JObject) -> Result<()> {
    if PROCESS.get().is_some() {
        return Ok(());
    }
    output::send_to_log();
    let signature = jni_sig!("()Landroid/content/Context;");
    let context = env.call_method(component, jni_str!("getApplicationContext"), signature, &[])?;
    let context = env.new_global_ref(context.l()?)?;
    tell_other_crates(env, &context)?;
    let signature = jni_sig!("()Ljava/lang/ClassLoader;");
    let loader = env.call_method(component, jni_str!("getClassLoader"), signature, &[])?;
    let loader = env.cast_local::<JClassLoader>(loader.l()?)?;
    let loader = env.new_global_ref(loader)?;
    PROCESS.get_or_init(|| Process { context, loader });
    Ok(())
}

// They ask `ndk-context`, which wants to be told once and keeps the pointers for good.
fn tell_other_crates(env: &mut Env, context: &JObject) -> Result<()> {
    static ONCE: Once = Once::new();
    let context = env.new_global_ref(context)?.into_raw();
    let vm = env.get_java_vm()?.get_raw();
    // SAFETY: both pointers stay valid, since nobody lets go of the reference.
    ONCE.call_once(|| unsafe {
        ndk_context::initialize_android_context(vm.cast(), context.cast());
    });
    Ok(())
}

/// Calls `f` with the context of the app on this thread, also where there is no activity. Returns `None` if `f`
/// fails.
pub fn with_context<T>(f: impl FnOnce(&mut Env, &JObject) -> Result<T>) -> Option<T> {
    let process = of_process()?;
    attached(|env| f(env, &process.context)).ok()
}

unsafe extern "C" {
    safe fn android_get_device_api_level() -> std::ffi::c_int;
}

/// Returns the API level of the system.
pub fn sdk_version() -> i32 {
    android_get_device_api_level()
}

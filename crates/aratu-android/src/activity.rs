//! Calls to the activity from any thread, and closures that Java calls back.

use std::sync::{Arc, Mutex, PoisonError};

use jni::objects::{JObject, JValue};
use jni::refs::Global;
use jni::sys::jlong;
use jni::{Env, JavaVM, jni_sig, jni_str};

pub(crate) type Task = Box<dyn FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send>;

struct Connection {
    vm: JavaVM,
    activity: Global<JObject<'static>>,
}

static CONNECTION: Mutex<Option<Arc<Connection>>> = Mutex::new(None);

pub(crate) fn connect(env: &mut Env, vm: &JavaVM, activity: &JObject) -> jni::errors::Result<()> {
    let connection = Connection {
        vm: vm.clone(),
        activity: env.new_global_ref(activity)?,
    };
    let mut current = CONNECTION.lock().unwrap_or_else(PoisonError::into_inner);
    *current = Some(Arc::new(connection));
    Ok(())
}

/// Calls `f` with the activity on this thread. Returns `None` if there is no activity or `f` fails.
pub fn with_activity<T>(f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    let current = CONNECTION.lock().unwrap_or_else(PoisonError::into_inner);
    let connection = Arc::clone(current.as_ref()?);
    drop(current);
    let Connection { vm, activity } = &*connection;
    vm.attach_current_thread(|env| f(env, activity)).ok()
}

/// Runs `task` with the activity on the main thread. An exception in it ends the app.
pub fn run_on_main_thread(
    task: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
) {
    with_activity(|env, activity| {
        let address = [JValue::Long(leak(task))];
        env.call_method(activity, jni_str!("postTask"), jni_sig!("(J)V"), &address)?;
        Ok(())
    });
}

/// Performs a `HapticFeedbackConstants`.
pub fn perform_haptic(constant: i32) {
    with_activity(|env, activity| {
        let constant = [JValue::Int(constant)];
        env.call_method(
            activity,
            jni_str!("performHaptic"),
            jni_sig!("(I)V"),
            &constant,
        )?;
        Ok(())
    });
}

/// Returns a `java.util.function.Consumer` that passes its first value to `f`, on the thread that
/// calls it. Only for the main thread, where the classes of the app can be found.
pub fn callback<'local>(
    env: &mut Env<'local>,
    f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
) -> jni::errors::Result<JObject<'local>> {
    let class = env.find_class(jni_str!("dev/aratu/NativeCallback"))?;
    env.new_object(class, jni_sig!("(J)V"), &[JValue::Long(leak(f))])
}

fn leak(
    task: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
) -> jlong {
    let task: Box<Task> = Box::new(Box::new(task));
    Box::into_raw(task).expose_provenance() as jlong
}

pub(crate) fn run_task(
    env: &mut Env,
    argument: &JObject,
    address: jlong,
) -> jni::errors::Result<()> {
    let task = std::ptr::with_exposed_provenance_mut::<Task>(address as usize);
    // SAFETY: `leak` gave this address, and Java passes it back once.
    let task = unsafe { Box::from_raw(task) };
    task(env, argument)
}

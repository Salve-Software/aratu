//! Calls to the activity and its delegate from any thread, and closures that Java calls back.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use jni::objects::{JClass, JObject, JValue};
use jni::refs::{Global, LoaderContext};
use jni::strings::JNIStr;
use jni::sys::jlong;
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str};

pub(crate) type Task = Box<dyn FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send>;

struct Connection {
    vm: JavaVM,
    activity: Global<JObject<'static>>,
    delegate: Global<JObject<'static>>,
}

static CONNECTION: Mutex<Option<Arc<Connection>>> = Mutex::new(None);

// Returns the `AratuDelegate` of the activity, whose methods native code calls.
pub(crate) fn connect(
    env: &mut Env,
    vm: &JavaVM,
    activity: &JObject,
) -> jni::errors::Result<Global<JObject<'static>>> {
    let delegate = delegate_of(env, activity)?;
    let connection = Connection {
        vm: vm.clone(),
        activity: env.new_global_ref(activity)?,
        delegate: env.new_global_ref(&delegate)?,
    };
    let mut current = CONNECTION.lock().unwrap_or_else(PoisonError::into_inner);
    *current = Some(Arc::new(connection));
    env.new_global_ref(&delegate)
}

fn delegate_of<'local>(
    env: &mut Env<'local>,
    activity: &JObject,
) -> jni::errors::Result<JObject<'local>> {
    let class = load_class(env, activity, jni_str!("dev.aratu.AratuDelegate"))?;
    let of = jni_sig!("(Landroid/content/Context;)Ldev/aratu/AratuDelegate;");
    env.call_static_method(class, jni_str!("of"), of, &[JValue::Object(activity)])?
        .l()
}

fn connection() -> Option<Arc<Connection>> {
    let current = CONNECTION.lock().unwrap_or_else(PoisonError::into_inner);
    current.clone()
}

/// Calls `f` with the activity on this thread. Returns `None` if there is no activity or `f` fails.
pub fn with_activity<T>(f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    let connection = connection()?;
    let Connection { vm, activity, .. } = &*connection;
    vm.attach_current_thread(|env| f(env, activity)).ok()
}

pub(crate) fn with_delegate<T>(
    f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
) -> Option<T> {
    let connection = connection()?;
    let Connection { vm, delegate, .. } = &*connection;
    vm.attach_current_thread(|env| f(env, delegate)).ok()
}

/// Finds a class of the app, on any thread, by its name with dots.
pub fn load_class<'local>(
    env: &mut Env<'local>,
    activity: &JObject,
    name: &'static JNIStr,
) -> jni::errors::Result<JClass<'local>> {
    LoaderContext::FromObject(activity).load_class(env, name, true)
}

pub(crate) struct NativeClass {
    name: &'static JNIStr,
    natives: fn() -> &'static [NativeMethod<'static>],
    loaded: OnceLock<Global<JClass<'static>>>,
}

impl NativeClass {
    pub(crate) const fn new(
        name: &'static JNIStr,
        natives: fn() -> &'static [NativeMethod<'static>],
    ) -> Self {
        Self {
            name,
            natives,
            loaded: OnceLock::new(),
        }
    }

    pub(crate) fn with<T>(
        &self,
        f: impl FnOnce(&mut Env, &JClass, &JObject) -> jni::errors::Result<T>,
    ) -> Option<T> {
        with_activity(|env, activity| {
            let class = if let Some(class) = self.loaded.get() {
                class
            } else {
                let class = self.load(env, activity)?;
                self.loaded.get_or_init(|| class)
            };
            f(env, class.as_ref(), activity)
        })
    }

    fn load(
        &self,
        env: &mut Env,
        activity: &JObject,
    ) -> jni::errors::Result<Global<JClass<'static>>> {
        let class = load_class(env, activity, self.name)?;
        // SAFETY: `native_method!` checks each signature, and the class declares these methods.
        unsafe { env.register_native_methods(&class, (self.natives)())? };
        env.new_global_ref(class)
    }
}

/// Runs `task` with the activity on the main thread. An exception in it ends the app.
pub fn run_on_main_thread(
    task: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
) {
    with_delegate(|env, delegate| {
        let address = [JValue::Long(leak(task))];
        env.call_method(delegate, jni_str!("postTask"), jni_sig!("(J)V"), &address)?;
        Ok(())
    });
}

/// Performs a `HapticFeedbackConstants`.
pub fn perform_haptic(constant: i32) {
    with_delegate(|env, delegate| {
        let constant = [JValue::Int(constant)];
        env.call_method(
            delegate,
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

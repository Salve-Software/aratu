//! Calls to the activity and its delegate from any thread, and closures that Java calls back.

use std::cell::OnceCell;
use std::sync::{Arc, OnceLock};

use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JObject, JValue};
use jni::refs::{Global, LoaderContext};
use jni::strings::{JNIStr, JNIString};
use jni::sys::jlong;
use jni::vm::AttachConfig;
use jni::{Env, EnvUnowned, JavaVM, NativeMethod, jni_sig, jni_str};

use crate::context;
use crate::inbox::{Inbox, acting_for};
use crate::turns::raw_env;

const LOCAL_REFERENCES: usize = 16;

pub(crate) type Task = Box<dyn FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send>;

/// Calls `f` with the activity on this thread: that of its app, or else the last one in front.
/// Returns `None` if there is no activity or `f` fails.
pub fn with_activity<T>(f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    let inbox = Inbox::of_this_thread_or_in_front()?;
    attached(|env| f(env, &inbox.activity)).ok()
}

pub(crate) fn with_delegate<T>(
    f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
) -> Option<T> {
    let inbox = Inbox::of_this_thread_or_in_front()?;
    attached(|env| f(env, &inbox.delegate)).ok()
}

// The virtual machine renames a thread that does not tell its name.
pub(crate) fn attached<T>(
    f: impl FnOnce(&mut Env) -> jni::errors::Result<T>,
) -> jni::errors::Result<T> {
    let name = OnceCell::new();
    let config = || {
        let name = name.get_or_init(|| std::thread::current().name().map(JNIString::from));
        let config = AttachConfig::new();
        name.iter()
            .fold(config, |config, name| config.thread_name(name))
    };
    JavaVM::singleton()?.attach_current_thread_with_config(config, None, f)
}

/// Finds a class of the app, on any thread, by its name with dots.
pub fn load_class<'local>(
    env: &mut Env<'local>,
    activity: &JObject,
    name: &'static JNIStr,
) -> jni::errors::Result<JClass<'local>> {
    LoaderContext::FromObject(activity).load_class(env, name, true)
}

/// A class of the app that calls functions of Rust. It is looked up once, by its name with dots.
pub struct NativeClass {
    name: &'static JNIStr,
    natives: fn() -> &'static [NativeMethod<'static>],
    loaded: OnceLock<Global<JClass<'static>>>,
}

impl NativeClass {
    pub const fn new(
        name: &'static JNIStr,
        natives: fn() -> &'static [NativeMethod<'static>],
    ) -> Self {
        Self {
            name,
            natives,
            loaded: OnceLock::new(),
        }
    }

    /// Calls `f` with the class and the activity. Returns `None` if there is no activity or `f` fails.
    pub fn with<T>(
        &self,
        f: impl FnOnce(&mut Env, &JClass, &JObject) -> jni::errors::Result<T>,
    ) -> Option<T> {
        with_activity(|env, activity| {
            let class = self.class(env, &LoaderContext::FromObject(activity))?;
            f(env, class, activity)
        })
    }

    /// Calls `f` with the class and the context of the app, also where there is no activity. Returns `None` if `f`
    /// fails.
    pub fn with_context<T>(
        &self,
        f: impl FnOnce(&mut Env, &JClass, &JObject) -> jni::errors::Result<T>,
    ) -> Option<T> {
        let process = context::of_process()?;
        context::with_context(|env, context| {
            let class = self.class(env, &LoaderContext::Loader(&process.loader))?;
            f(env, class, context)
        })
    }

    fn class(
        &self,
        env: &mut Env,
        loader: &LoaderContext,
    ) -> jni::errors::Result<&JClass<'static>> {
        if let Some(class) = self.loaded.get() {
            return Ok(class.as_ref());
        }
        let class = loader.load_class(env, self.name, true)?;
        let natives = (self.natives)();
        if !natives.is_empty() {
            // SAFETY: `native_method!` checks each signature, and the class declares these methods.
            unsafe { env.register_native_methods(&class, natives)? };
        }
        let class = env.new_global_ref(class)?;
        Ok(self.loaded.get_or_init(|| class).as_ref())
    }
}

/// Runs `task` with the activity on the main thread, at once if this is that thread. An exception in
/// it ends the app.
pub fn run_on_main_thread(
    task: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
) {
    if is_main_thread() {
        run_at_once(Box::new(task));
    } else {
        post(Box::new(task));
    }
}

fn post(task: Task) {
    let Some(inbox) = Inbox::of_this_thread_or_in_front() else {
        return;
    };
    let app = Arc::clone(&inbox);
    let task: Task = Box::new(|env, activity| acting_for(Some(app), || task(env, activity)));
    let _ = attached(|env| {
        let delegate: &JObject = &inbox.delegate;
        let address = [JValue::Long(leak(task))];
        env.call_method(delegate, jni_str!("postTask"), jni_sig!("(J)V"), &address)?;
        Ok(())
    });
}

fn is_main_thread() -> bool {
    // SAFETY: neither takes anything, and both always succeed.
    unsafe { libc::gettid() == libc::getpid() }
}

// What it throws goes on to the Java code beneath, as from a method of its own.
fn run_at_once(task: Task) {
    let (Some(inbox), Some(env)) = (Inbox::of_this_thread_or_in_front(), raw_env()) else {
        return;
    };
    // SAFETY: this is the environment of this thread.
    let mut env = unsafe { EnvUnowned::from_raw(env) };
    let ran = env
        .with_env(|env| env.with_local_frame(LOCAL_REFERENCES, |env| task(env, &inbox.activity)));
    ran.resolve::<ThrowRuntimeExAndDefault>();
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

/// Hides the bars of the system, or shows them again.
pub fn set_bars_hidden(is_hidden: bool) {
    with_delegate(|env, delegate| {
        let is_hidden = [JValue::Bool(is_hidden)];
        env.call_method(
            delegate,
            jni_str!("setBarsHidden"),
            jni_sig!("(Z)V"),
            &is_hidden,
        )?;
        Ok(())
    });
}

/// Has the icons of the status bar and of the buttons at the bottom be light or dark, or as the appearance of
/// the app has them.
pub fn set_bar_icons(are_light: [Option<bool>; 2]) {
    let number =
        |are_light: Option<bool>| are_light.map_or(0, |are_light| if are_light { 1 } else { 2 });
    with_delegate(|env, delegate| {
        let icons = are_light.map(|icons| JValue::Int(number(icons)));
        env.call_method(delegate, jni_str!("setBarIcons"), jni_sig!("(II)V"), &icons)?;
        Ok(())
    });
}

/// Has TalkBack say a text.
pub fn announce(text: &str) {
    with_delegate(|env, delegate| {
        let text = env.new_string(text)?;
        env.call_method(
            delegate,
            jni_str!("announce"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&text)],
        )?;
        Ok(())
    });
}

/// Returns whether a finger explores the screen and hears what is under it, as with TalkBack.
pub fn is_explored_by_touch() -> bool {
    let is_explored = with_delegate(|env, delegate| {
        let name = jni_str!("isExploredByTouch");
        env.call_method(delegate, name, jni_sig!("()Z"), &[])?.z()
    });
    is_explored.unwrap_or(false)
}

/// Returns a `java.util.function.Consumer` that passes its first value to `f`, on the thread that
/// calls it. Only for the main thread, where the classes of the app can be found.
pub fn callback<'local>(
    env: &mut Env<'local>,
    f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
) -> jni::errors::Result<JObject<'local>> {
    consumer(env, Box::new(f))
}

/// Returns a `KeptAsk` with this name, for an activity whose answer the next process may ask for. It is null
/// without a name. Only for the main thread.
pub fn kept_ask<'local>(
    env: &mut Env<'local>,
    ask: Option<(&str, bool)>,
) -> jni::errors::Result<JObject<'local>> {
    let Some((name, is_again)) = ask else {
        return Ok(JObject::null());
    };
    let name = env.new_string(name)?;
    let arguments = [JValue::Object(&name), JValue::Bool(is_again)];
    let class = env.find_class(jni_str!("dev/aratu/KeptAsk"))?;
    env.new_object(class, jni_sig!("(Ljava/lang/String;Z)V"), &arguments)
}

fn consumer<'local>(env: &mut Env<'local>, f: Task) -> jni::errors::Result<JObject<'local>> {
    let class = env.find_class(jni_str!("dev/aratu/NativeCallback"))?;
    let app = Inbox::of_this_thread_or_in_front().map(|inbox| inbox.number);
    let f: Task =
        Box::new(move |env, value| acting_for(app.and_then(Inbox::numbered), || f(env, value)));
    env.new_object(class, jni_sig!("(J)V"), &[JValue::Long(leak(f))])
}

fn leak(task: Task) -> jlong {
    Box::into_raw(Box::new(task)).expose_provenance() as jlong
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

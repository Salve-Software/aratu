//! HTTP through the system's own connections, which `Net`, in Java, waits for on its threads.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_net::{Callback, Error, Request, RequestHandle, Response};
use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::refs::{Global, LoaderContext};
use jni::sys::{jint, jlong};
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str, native_method};

/// The class of the running virtual machine that sends requests, and the activity it does it for.
struct Java {
    vm: JavaVM,
    activity: Global<JObject<'static>>,
    class: Option<Global<JClass<'static>>>,
}

static JAVA: Mutex<Option<Java>> = Mutex::new(None);
static NEXT: AtomicI64 = AtomicI64::new(0);
/// Who hears the answers to the requests on their way, by number.
static WAITING: Mutex<Option<HashMap<jlong, Callback>>> = Mutex::new(None);

const NATIVES: [NativeMethod; 2] = [
    native_method! {
        static fn answered(number: jlong, status: jint, headers: JString[], body: jbyte[]),
    },
    native_method! {
        static fn failed(number: jlong, problem: jint, what: JString),
    },
];

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Has requests be sent for an activity, in the place of the one before.
pub(crate) fn connect(env: &mut Env, vm: &JavaVM, activity: &JObject) -> jni::errors::Result<()> {
    *lock(&JAVA) = Some(Java {
        vm: vm.clone(),
        activity: env.new_global_ref(activity)?,
        class: None,
    });
    Ok(())
}

/// The class, which is not loaded before the first request.
fn load(env: &mut Env, activity: &JObject) -> jni::errors::Result<Global<JClass<'static>>> {
    let loader = LoaderContext::FromObject(activity);
    let class = loader.load_class(env, jni_str!("dev.aratu.Net"), true)?;
    // SAFETY: `native_method!` builds each function from the signature it names, and the class
    // declares natives with those names and signatures.
    unsafe { env.register_native_methods(&class, &NATIVES)? };
    env.new_global_ref(class)
}

/// Sends a request, and has the answer heard on a thread of Java's.
pub fn send(request: Request, hear: Callback) -> RequestHandle {
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut waiting = lock(&WAITING);
    waiting.get_or_insert_default().insert(number, hear);
    drop(waiting);
    if let Err(problem) = call(|env, class, activity| ask(env, class, activity, number, &request)) {
        if let Some(hear) = take(number) {
            hear(Err(Error::Broken(problem.to_string())));
        }
        return RequestHandle::done();
    }
    RequestHandle::new(move || {
        if take(number).is_some() {
            let given_up = call(|env, class, _| {
                let number = [JValue::Long(number)];
                env.call_static_method(class, jni_str!("giveUp"), jni_sig!("(J)V"), &number)?;
                Ok(())
            });
            drop(given_up);
        }
    })
}

fn take(number: jlong) -> Option<Callback> {
    lock(&WAITING).as_mut()?.remove(&number)
}

fn ask(
    env: &mut Env,
    class: &JClass,
    activity: &JObject,
    number: jlong,
    request: &Request,
) -> jni::errors::Result<()> {
    let method = env.new_string(request.method.name())?;
    let url = env.new_string(&request.url)?;
    let headers = JObjectArray::<JString>::new(env, 2 * request.headers.len(), JString::null())?;
    let words = request
        .headers
        .iter()
        .flat_map(|(name, value)| [name, value]);
    for (at, word) in words.enumerate() {
        let word = env.new_string(word)?;
        headers.set_element(env, at, &word)?;
        env.delete_local_ref(word);
    }
    let body = env.byte_array_from_slice(&request.body)?;
    let timeout = i32::try_from(request.timeout.as_millis()).unwrap_or(i32::MAX);
    env.call_static_method(
        class,
        jni_str!("send"),
        jni_sig!(
            "(Landroid/content/Context;JLjava/lang/String;Ljava/lang/String;\
             [Ljava/lang/String;[BI)V"
        ),
        &[
            JValue::Object(activity),
            JValue::Long(number),
            JValue::Object(&method),
            JValue::Object(&url),
            JValue::Object(&headers),
            JValue::Object(&body),
            JValue::Int(timeout),
        ],
    )?;
    Ok(())
}

/// Calls into the class that sends requests, for the activity there is.
fn call(
    run: impl FnOnce(&mut Env, &JClass, &JObject) -> jni::errors::Result<()>,
) -> jni::errors::Result<()> {
    let mut java = lock(&JAVA);
    let Some(java) = &mut *java else {
        return Err(jni::errors::Error::NullPtr("no activity runs"));
    };
    let Java {
        vm,
        activity,
        class,
    } = java;
    vm.attach_current_thread(|env| {
        let class = match class {
            Some(class) => class,
            None => class.insert(load(env, activity.as_ref())?),
        };
        run(env, class.as_ref(), activity.as_ref())
    })
}

fn answered<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jlong,
    status: jint,
    headers: JObjectArray<'local, JString<'local>>,
    body: JByteArray<'local>,
) -> jni::errors::Result<()> {
    let Some(hear) = take(number) else {
        return Ok(());
    };
    let mut words = Vec::new();
    for at in 0..headers.len(env)? {
        let word = headers.get_element(env, at)?;
        words.push(word.try_to_string(env)?);
        env.delete_local_ref(word);
    }
    let mut words = words.into_iter();
    let headers = std::iter::from_fn(|| words.next().zip(words.next())).collect();
    hear(Ok(Response {
        status: u16::try_from(status).unwrap_or(0),
        headers,
        body: env.convert_byte_array(body)?,
    }));
    Ok(())
}

fn failed<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jlong,
    problem: jint,
    what: JString<'local>,
) -> jni::errors::Result<()> {
    let Some(hear) = take(number) else {
        return Ok(());
    };
    let what = what.try_to_string(env)?;
    hear(Err(match problem {
        1 => Error::Address(what),
        2 => Error::Unreachable,
        3 => Error::TimedOut,
        4 => Error::Untrusted,
        _ => Error::Broken(what),
    }));
    Ok(())
}

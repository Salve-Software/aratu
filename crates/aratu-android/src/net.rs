//! HTTP requests, sent by `HttpClient` in Java.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_net::{Callback, Error, Request, RequestHandle, Response};
use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::refs::{Global, LoaderContext};
use jni::sys::{jint, jlong};
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str, native_method};

struct Client {
    vm: JavaVM,
    activity: Global<JObject<'static>>,
    class: Option<Global<JClass<'static>>>,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);
static NEXT_ID: AtomicI64 = AtomicI64::new(0);
static CALLBACKS: Mutex<Option<HashMap<jlong, Callback>>> = Mutex::new(None);

const NATIVES: [NativeMethod; 2] = [
    native_method! {
        static fn succeeded(id: jlong, status: jint, headers: JString[], body: jbyte[]),
    },
    native_method! {
        static fn failed(id: jlong, error: jint, message: JString),
    },
];

/// Sends a request. The callback runs on a Java thread.
pub fn send(request: Request, callback: Callback) -> RequestHandle {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    lock(&CALLBACKS)
        .get_or_insert_default()
        .insert(id, callback);
    let sent = with_client(|env, class, activity| call_send(env, class, activity, id, &request));
    if let Err(error) = sent {
        if let Some(callback) = take_callback(id) {
            callback(Err(Error::Other(error.to_string())));
        }
        return RequestHandle::done();
    }
    RequestHandle::new(move || cancel(id))
}

pub(crate) fn connect(env: &mut Env, vm: &JavaVM, activity: &JObject) -> jni::errors::Result<()> {
    *lock(&CLIENT) = Some(Client {
        vm: vm.clone(),
        activity: env.new_global_ref(activity)?,
        class: None,
    });
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn take_callback(id: jlong) -> Option<Callback> {
    lock(&CALLBACKS).as_mut()?.remove(&id)
}

fn cancel(id: jlong) {
    if take_callback(id).is_none() {
        return;
    }
    let _ = with_client(|env, class, _| {
        let id = [JValue::Long(id)];
        env.call_static_method(class, jni_str!("cancel"), jni_sig!("(J)V"), &id)?;
        Ok(())
    });
}

fn with_client(
    run: impl FnOnce(&mut Env, &JClass, &JObject) -> jni::errors::Result<()>,
) -> jni::errors::Result<()> {
    let mut client = lock(&CLIENT);
    let Some(client) = &mut *client else {
        return Err(jni::errors::Error::NullPtr("no activity"));
    };
    let Client {
        vm,
        activity,
        class,
    } = client;
    vm.attach_current_thread(|env| {
        let class = match class {
            Some(class) => class,
            None => class.insert(load_class(env, activity.as_ref())?),
        };
        run(env, class.as_ref(), activity.as_ref())
    })
}

fn load_class(env: &mut Env, activity: &JObject) -> jni::errors::Result<Global<JClass<'static>>> {
    let loader = LoaderContext::FromObject(activity);
    let class = loader.load_class(env, jni_str!("dev.aratu.HttpClient"), true)?;
    // SAFETY: `native_method!` checks each signature, and the class declares these methods.
    unsafe { env.register_native_methods(&class, &NATIVES)? };
    env.new_global_ref(class)
}

fn call_send(
    env: &mut Env,
    class: &JClass,
    activity: &JObject,
    id: jlong,
    request: &Request,
) -> jni::errors::Result<()> {
    let method = env.new_string(request.method.name())?;
    let url = env.new_string(&request.url)?;
    let headers = JObjectArray::<JString>::new(env, 2 * request.headers.len(), JString::null())?;
    let words = request
        .headers
        .iter()
        .flat_map(|(name, value)| [name, value]);
    for (index, word) in words.enumerate() {
        let word = env.new_string(word)?;
        headers.set_element(env, index, &word)?;
        env.delete_local_ref(word);
    }
    let body = env.byte_array_from_slice(&request.body)?;
    let timeout_millis = i32::try_from(request.timeout.as_millis()).unwrap_or(i32::MAX);
    env.call_static_method(
        class,
        jni_str!("send"),
        jni_sig!(
            "(Landroid/content/Context;JLjava/lang/String;Ljava/lang/String;\
             [Ljava/lang/String;[BI)V"
        ),
        &[
            JValue::Object(activity),
            JValue::Long(id),
            JValue::Object(&method),
            JValue::Object(&url),
            JValue::Object(&headers),
            JValue::Object(&body),
            JValue::Int(timeout_millis),
        ],
    )?;
    Ok(())
}

fn succeeded<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    status: jint,
    headers: JObjectArray<'local, JString<'local>>,
    body: JByteArray<'local>,
) -> jni::errors::Result<()> {
    let Some(callback) = take_callback(id) else {
        return Ok(());
    };
    let mut words = Vec::new();
    for index in 0..headers.len(env)? {
        let word = headers.get_element(env, index)?;
        words.push(word.try_to_string(env)?);
        env.delete_local_ref(word);
    }
    let mut words = words.into_iter();
    let headers = std::iter::from_fn(|| words.next().zip(words.next())).collect();
    callback(Ok(Response {
        status: u16::try_from(status).unwrap_or(0),
        headers,
        body: env.convert_byte_array(body)?,
    }));
    Ok(())
}

fn failed<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    error: jint,
    message: JString<'local>,
) -> jni::errors::Result<()> {
    let Some(callback) = take_callback(id) else {
        return Ok(());
    };
    let message = message.try_to_string(env)?;
    callback(Err(match error {
        1 => Error::InvalidUrl(message),
        2 => Error::Unreachable,
        3 => Error::TimedOut,
        4 => Error::Untrusted,
        _ => Error::Other(message),
    }));
    Ok(())
}

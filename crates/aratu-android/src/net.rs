//! HTTP requests, sent by `HttpClient` in Java, and WebSockets.

mod registry;
pub mod websocket;

use aratu_net::{Error, Receive, Request, RequestHandle, Response};
use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::sys::{jint, jlong};
use jni::{Env, NativeMethod, jni_sig, jni_str, native_method};

use self::registry::Registry;
use crate::activity::NativeClass;

static HTTP_CLIENT: NativeClass = NativeClass::new(jni_str!("dev.aratu.HttpClient"), || {
    const NATIVES: [NativeMethod; 3] = [
        native_method! {
            static fn head_arrived(id: jlong, status: jint, url: JString, headers: JString[]),
        },
        native_method! {
            static fn body_arrived(id: jlong, buffer: jbyte[], count: jint),
        },
        native_method! {
            static fn ended(id: jlong, error: jint, message: JString),
        },
    ];
    &NATIVES
});
static RECEIVERS: Registry<Box<dyn Receive>> = Registry::new();

/// Sends a request. The receiver is called on a Java thread.
pub fn send(request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    let id = RECEIVERS.add(receiver);
    let sent =
        HTTP_CLIENT.with(|env, class, activity| call_send(env, class, activity, id, &request));
    if sent.is_none() {
        if let Some(receiver) = RECEIVERS.take(id) {
            receiver.end(Err(Error::Other("the activity is not there".into())));
        }
        return RequestHandle::done();
    }
    RequestHandle::new(move || cancel(id))
}

fn cancel(id: jlong) {
    if !RECEIVERS.remove(id) {
        return;
    }
    HTTP_CLIENT.with(|env, class, _| {
        let id = [JValue::Long(id)];
        env.call_static_method(class, jni_str!("cancel"), jni_sig!("(J)V"), &id)?;
        Ok(())
    });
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
            JValue::Int(timeout_millis(request)),
        ],
    )?;
    Ok(())
}

fn timeout_millis(request: &Request) -> jint {
    jint::try_from(request.timeout.as_millis()).unwrap_or(jint::MAX)
}

fn bytes_of(env: &Env, buffer: &JByteArray, count: jint) -> jni::errors::Result<Vec<u8>> {
    let mut bytes = vec![0; usize::try_from(count).unwrap_or(0)];
    buffer.get_region(env, 0, &mut bytes)?;
    Ok(bytes.into_iter().map(i8::cast_unsigned).collect())
}

fn to_result(env: &Env, error: jint, message: &JString) -> jni::errors::Result<Result<(), Error>> {
    let message = message.try_to_string(env)?;
    Ok(Err(match error {
        0 => return Ok(Ok(())),
        1 => Error::InvalidUrl(message),
        2 => Error::Unreachable,
        3 => Error::TimedOut,
        4 => Error::Untrusted,
        _ => Error::Other(message),
    }))
}

fn head_arrived<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    status: jint,
    url: JString<'local>,
    headers: JObjectArray<'local, JString<'local>>,
) -> jni::errors::Result<()> {
    let mut words = Vec::new();
    for index in 0..headers.len(env)? {
        let word = headers.get_element(env, index)?;
        words.push(word.try_to_string(env)?);
        env.delete_local_ref(word);
    }
    let mut words = words.into_iter();
    let response = Response {
        status: u16::try_from(status).unwrap_or(0),
        url: url.try_to_string(env)?,
        headers: std::iter::from_fn(|| words.next().zip(words.next())).collect(),
        body: Vec::new(),
    };
    RECEIVERS.with(id, |receiver| receiver.head(response));
    Ok(())
}

fn body_arrived<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    buffer: JByteArray<'local>,
    count: jint,
) -> jni::errors::Result<()> {
    let bytes = bytes_of(env, &buffer, count)?;
    RECEIVERS.with(id, |receiver| receiver.data(&bytes));
    Ok(())
}

fn ended<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    error: jint,
    message: JString<'local>,
) -> jni::errors::Result<()> {
    let result = to_result(env, error, &message)?;
    if let Some(receiver) = RECEIVERS.take(id) {
        receiver.end(result);
    }
    Ok(())
}

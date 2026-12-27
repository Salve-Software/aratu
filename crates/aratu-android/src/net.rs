//! HTTP requests, sent by `HttpClient` in Java, and WebSockets.

pub mod monitor;
mod registry;
pub mod websocket;

use aratu_net::{Body, Error, Receive, Request, RequestHandle, Response};
use jni::objects::{JByteArray, JByteBuffer, JClass, JObject, JObjectArray, JString, JValue};
use jni::strings::JNIStr;
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, NativeMethod, jni_sig, jni_str, native_method};

use self::registry::Registry;
use crate::activity::NativeClass;

static HTTP_CLIENT: NativeClass = NativeClass::new(jni_str!("dev.aratu.HttpClient"), || {
    const NATIVES: [NativeMethod; 5] = [
        native_method! {
            static fn read_body(
                id: jlong,
                offset: jlong,
                into: java.nio.ByteBuffer,
                start: jint,
                room: jint,
            ) -> jint,
        },
        native_method! {
            static fn head_arrived(id: jlong, status: jint, url: JString, headers: JString[]),
        },
        native_method! {
            static fn body_arrived(id: jlong, buffer: jbyte[], count: jint) -> jboolean,
        },
        native_method! {
            static fn buffer_arrived(
                id: jlong,
                buffer: java.nio.ByteBuffer,
                count: jint,
            ) -> jint,
        },
        native_method! {
            static fn ended(id: jlong, error: jint, message: JString),
        },
    ];
    &NATIVES
});
static EXCHANGES: Registry<Exchange> = Registry::new();

struct Exchange {
    receiver: Box<dyn Receive>,
    body: Body,
    failure: Option<Error>,
}

/// Sends a request. The receiver is called on a Java thread.
pub fn send(request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    send_with(request, receiver, Client::Newest)
}

/// Sends a request as on Android 13 and older, for tests.
#[doc(hidden)]
pub fn send_as_before(request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    send_with(request, receiver, Client::Connection)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Client {
    Newest,
    Connection,
}

fn send_with(mut request: Request, receiver: Box<dyn Receive>, client: Client) -> RequestHandle {
    let body = match request.take_body() {
        Ok(body) => body,
        Err(error) => {
            receiver.end(Err(error));
            return RequestHandle::done();
        }
    };
    let length = body.length();
    let id = EXCHANGES.add(Exchange {
        receiver,
        body,
        failure: None,
    });
    let sent = HTTP_CLIENT.with(|env, class, activity| {
        call_send(env, (class, activity), id, (&request, length), client)
    });
    if sent.is_none() {
        if let Some(Exchange { receiver, .. }) = EXCHANGES.take(id) {
            receiver.end(Err(Error::Other("the activity is not there".into())));
        }
        return RequestHandle::done();
    }
    RequestHandle::new(
        move || call(jni_str!("resume"), id),
        move || {
            if EXCHANGES.remove(id) {
                call(jni_str!("cancel"), id);
            }
        },
    )
}

fn call(method: &'static JNIStr, id: jlong) {
    HTTP_CLIENT.with(|env, class, _| {
        let id = [JValue::Long(id)];
        env.call_static_method(class, method, jni_sig!("(J)V"), &id)?;
        Ok(())
    });
}

fn call_send(
    env: &mut Env,
    (class, activity): (&JClass, &JObject),
    id: jlong,
    (request, length): (&Request, u64),
    client: Client,
) -> jni::errors::Result<()> {
    let method = env.new_string(request.method.name())?;
    let url = env.new_string(&request.url)?;
    let words = request.sent_headers().flat_map(<[&str; 2]>::from);
    let words: Vec<_> = words.collect();
    let headers = JObjectArray::<JString>::new(env, words.len(), JString::null())?;
    for (index, word) in words.into_iter().enumerate() {
        let word = env.new_string(word)?;
        headers.set_element(env, index, &word)?;
        env.delete_local_ref(word);
    }
    env.call_static_method(
        class,
        jni_str!("send"),
        jni_sig!(
            "(Landroid/content/Context;JLjava/lang/String;Ljava/lang/String;\
             [Ljava/lang/String;JIZ)V"
        ),
        &[
            JValue::Object(activity),
            JValue::Long(id),
            JValue::Object(&method),
            JValue::Object(&url),
            JValue::Object(&headers),
            JValue::Long(length.cast_signed()),
            JValue::Int(timeout_millis(request)),
            JValue::Bool(client == Client::Connection),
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
    EXCHANGES.with(id, |exchange| {
        let length = exchange.body.length();
        if length > 0 {
            exchange.receiver.sent(length, length);
        }
        exchange.receiver.head(response);
    });
    Ok(())
}

// What comes before an offset was taken by the network when Java asks for more.
fn read_body<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    offset: jlong,
    into: JByteBuffer<'local>,
    start: jint,
    room: jint,
) -> jni::errors::Result<jint> {
    let address = env.get_direct_buffer_address(&into)?;
    let [start, room] = [start, room].map(|at| usize::try_from(at).unwrap_or(0));
    // SAFETY: Java has this much room after `start`, and leaves it alone until we return.
    let into = unsafe { std::slice::from_raw_parts_mut(address.add(start), room) };
    let read = EXCHANGES.with(id, |exchange| {
        let offset = offset.cast_unsigned();
        exchange.receiver.sent(offset, exchange.body.length());
        let read = exchange.body.read_at(offset, into);
        read.map_err(|error| exchange.failure = Some(error)).ok()
    });
    Ok(jint::try_from(read.flatten().unwrap_or(0)).unwrap_or(0))
}

fn receive(id: jlong, bytes: &[u8]) -> usize {
    let room = EXCHANGES.with(id, |Exchange { receiver, .. }| {
        receiver.data(bytes);
        receiver.room()
    });
    room.unwrap_or(0)
}

fn body_arrived<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    buffer: JByteArray<'local>,
    count: jint,
) -> jni::errors::Result<jboolean> {
    let bytes = bytes_of(env, &buffer, count)?;
    let room = receive(id, &bytes);
    Ok(room == 0)
}

fn buffer_arrived<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    buffer: JByteBuffer<'local>,
    count: jint,
) -> jni::errors::Result<jint> {
    let address = env.get_direct_buffer_address(&buffer)?;
    let length = usize::try_from(count).unwrap_or(0);
    // SAFETY: Java has just filled this many bytes of the buffer, and leaves it alone until we return.
    let bytes = unsafe { std::slice::from_raw_parts(address, length) };
    let room = receive(id, bytes);
    Ok(jint::try_from(room).unwrap_or(jint::MAX))
}

fn ended<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    error: jint,
    message: JString<'local>,
) -> jni::errors::Result<()> {
    let result = to_result(env, error, &message)?;
    if let Some(Exchange {
        receiver, failure, ..
    }) = EXCHANGES.take(id)
    {
        receiver.end(failure.map_or(result, Err));
    }
    Ok(())
}

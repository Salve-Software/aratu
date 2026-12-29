//! WebSockets, over connections of `SocketClient` in Java.

use aratu_net::websocket::{Address, Client, Listen, Message, Socket, close_frame, encode};
use aratu_net::{Error, Request, Result};
use jni::objects::{JByteArray, JClass, JString, JValue};
use jni::sys::{jint, jlong};
use jni::{Env, NativeMethod, jni_sig, jni_str, native_method};

use super::registry::Registry;
use super::{bytes_of, timeout_millis, to_result};
use crate::activity::NativeClass;

const NORMAL_CLOSURE: u16 = 1_000;

static SOCKET_CLIENT: NativeClass = NativeClass::new(jni_str!("dev.aratu.SocketClient"), || {
    const NATIVES: [NativeMethod; 2] = [
        native_method! {
            static fn received(id: jlong, buffer: jbyte[], count: jint),
        },
        native_method! {
            static fn ended(id: jlong, error: jint, message: JString),
        },
    ];
    &NATIVES
});
static CLIENTS: Registry<Client> = Registry::new();

struct JavaSocket(Option<jlong>);

impl Socket for JavaSocket {
    fn send(&self, message: Message) {
        if let Some(id) = self.0 {
            write(id, &encode(&message));
        }
    }
}

impl Drop for JavaSocket {
    fn drop(&mut self) {
        if let Some(id) = self.0
            && CLIENTS.remove(id)
        {
            write(id, &close_frame(NORMAL_CLOSURE));
            close(id);
        }
    }
}

/// Opens a WebSocket. The listener is called on a Java thread.
pub fn connect(request: Request, listener: Box<dyn Listen>) -> Box<dyn Socket> {
    Box::new(JavaSocket(open(&request, listener)))
}

fn open(request: &Request, listener: Box<dyn Listen>) -> Option<jlong> {
    let address = match Address::parse(&request.url) {
        Ok(address) => address,
        Err(error) => {
            listener.closed(Err(error));
            return None;
        }
    };
    let (client, first_bytes) = Client::new(&address, request, listener).ok()?;
    let id = CLIENTS.add(client);
    let opened = SOCKET_CLIENT.with_context(|env, class, _| {
        let host = env.new_string(&address.host)?;
        let first_bytes = env.byte_array_from_slice(&first_bytes)?;
        env.call_static_method(
            class,
            jni_str!("open"),
            jni_sig!("(JLjava/lang/String;IZI[B)V"),
            &[
                JValue::Long(id),
                JValue::Object(&host),
                JValue::Int(address.port.into()),
                JValue::Bool(address.is_secure),
                JValue::Int(timeout_millis(request)),
                JValue::Object(&first_bytes),
            ],
        )?;
        Ok(())
    });
    if opened.is_none() {
        end(id, Err(Error::Other("the activity is not there".into())));
    }
    Some(id)
}

fn write(id: jlong, bytes: &[u8]) {
    SOCKET_CLIENT.with_context(|env, class, _| {
        let bytes = env.byte_array_from_slice(bytes)?;
        let arguments = [JValue::Long(id), JValue::Object(&bytes)];
        env.call_static_method(class, jni_str!("send"), jni_sig!("(J[B)V"), &arguments)?;
        Ok(())
    });
}

fn close(id: jlong) {
    SOCKET_CLIENT.with_context(|env, class, _| {
        let id = [JValue::Long(id)];
        env.call_static_method(class, jni_str!("closeAfterWrites"), jni_sig!("(J)V"), &id)?;
        Ok(())
    });
}

fn end(id: jlong, result: Result<()>) {
    if let Some(mut client) = CLIENTS.take(id) {
        client.end(result);
    }
}

fn received<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    buffer: JByteArray<'local>,
    count: jint,
) -> jni::errors::Result<()> {
    let bytes = bytes_of(env, &buffer, count)?;
    let goes_on = CLIENTS.with(id, |client| {
        client.receive(&bytes, |answer| write(id, &answer))
    });
    if goes_on == Some(false) {
        CLIENTS.remove(id);
        close(id);
    }
    Ok(())
}

fn ended<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    error: jint,
    message: JString<'local>,
) -> jni::errors::Result<()> {
    end(id, to_result(env, error, &message)?);
    Ok(())
}

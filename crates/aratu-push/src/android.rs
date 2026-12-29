//! `dev.aratu.push.Push`, which tells what Firebase says on threads of its own.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use aratu_android::{NativeClass, text_of};
use aratu_ui::Sender;
use jni::objects::{JClass, JObjectArray, JString, JValue};
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use crate::phone::Told;
use crate::{Message, Service, Token, words};

const NATIVES: [NativeMethod; 3] = [
    native_method! {
        static fn registered(installation: JString),
    },
    native_method! {
        static fn failed(why: JString),
    },
    native_method! {
        static fn received(said: JString[]),
    },
];

static PUSH: NativeClass = NativeClass::new(jni_str!("dev.aratu.push.Push"), || &NATIVES);
static TELLER: Mutex<Option<Sender<Told>>> = Mutex::new(None);

pub(crate) fn prepare() {}

pub(crate) fn tell(teller: Sender<Told>) {
    *TELLER.lock().unwrap_or_else(PoisonError::into_inner) = Some(teller);
    PUSH.with_context(|env, class, _| {
        env.call_static_method(class, jni_str!("listen"), jni_sig!("()V"), &[])
            .map(drop)
    });
}

pub(crate) fn register() {
    PUSH.with_context(|env, class, context| {
        let signature = jni_sig!("(Landroid/content/Context;)V");
        let arguments = [JValue::Object(context)];
        env.call_static_method(class, jni_str!("register"), signature, &arguments)
            .map(drop)
    });
}

fn pass_on(told: Told) {
    let teller = TELLER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(teller) = &*teller {
        teller.send(told);
    }
}

// Firebase shows nothing by itself while the app is open.
pub(crate) fn answer(_number: u64, message: Message, is_shown: bool) {
    if is_shown {
        message.show();
    }
}

fn registered<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    installation: JString<'local>,
) -> errors::Result<()> {
    if let Some(value) = text_of(env, &installation)? {
        let service = Service::Firebase;
        pass_on(Told::Token(Token { service, value }));
    }
    Ok(())
}

fn failed<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    why: JString<'local>,
) -> errors::Result<()> {
    let why = text_of(env, &why)?.unwrap_or_default();
    eprintln!(
        "there is no token for notifications from a server: {why}\n\
         `aratu docs push` tells what Firebase needs for one"
    );
    Ok(())
}

fn received<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    said: JObjectArray<'local, JString<'local>>,
) -> errors::Result<()> {
    let mut texts = Vec::new();
    for index in 0..said.len(env)? {
        let word = said.get_element(env, index)?;
        texts.push(text_of(env, &word)?.unwrap_or_default());
        env.delete_local_ref(word);
    }
    let mut texts = texts.into_iter();
    let mut next = || texts.next().unwrap_or_default();
    let (id, title, body) = (next(), next(), next());
    let mut data = BTreeMap::new();
    while let Some(name) = texts.next() {
        data.insert(name, texts.next().unwrap_or_default());
    }
    pass_on(Told::Message(0, words::message(id, title, body, data)));
    Ok(())
}

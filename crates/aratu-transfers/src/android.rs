//! The jobs by which Android keeps the process while transfers are under way, and starts it again, by
//! `TransferJob` in Java.

use aratu_android::{NativeClass, prepare_process};
use aratu_ui::{Phrase, ReplySender, Sender};
use jni::errors::Result;
use jni::objects::{JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, NativeMethod, jni_sig, jni_str, native_method};

use crate::carrier::{self, jobs};
use crate::center::News;
use crate::record::{Id, Kind, Record, Terms};
use crate::store::Store;

static JOB: NativeClass = NativeClass::new(jni_str!("dev.aratu.transfers.TransferJob"), || {
    const NATIVES: [NativeMethod; 3] = [
        native_method! {
            java_type = "dev.aratu.transfers.TransferJob",
            static extern fn attend(app: android.content.Context, terms: jint) -> JString,
        },
        native_method! {
            java_type = "dev.aratu.transfers.TransferJob",
            static extern fn leave(terms: jint, is_offline: jboolean),
        },
        native_method! {
            java_type = "dev.aratu.transfers.TransferJob",
            static extern fn stop(app: android.content.Context, terms: jint),
        },
    ];
    &NATIVES
});

const UNKNOWN_BYTES: jlong = -1;

pub(crate) fn prepare() {}

pub(crate) fn listen(words: Sender<News>) {
    carrier::listen(words);
}

pub(crate) fn network_changed(is_there: bool) {
    carrier::network_changed(is_there);
}

// The process carries it at once if it may, and a job sees to it that there is one.
pub(crate) fn begin(record: &Record) {
    if !jobs::begin_with_a_job(Store::of_this_app(), record) {
        schedule(record);
    }
}

fn schedule(record: &Record) {
    let bytes = record.bytes.whole.map_or(UNKNOWN_BYTES, u64::cast_signed);
    let (to_bring, to_send) = match record.kind {
        Kind::Download(_) => (bytes, 0),
        Kind::Upload => (0, bytes),
    };
    JOB.with_context(|env, class, context| {
        let title = match &record.title {
            Some(title) => env.new_string(title)?.into(),
            None => JObject::null(),
        };
        let channel = env.new_string(Phrase::Progress.text())?;
        env.call_static_method(
            class,
            jni_str!("schedule"),
            jni_sig!("(Landroid/content/Context;IZJJLjava/lang/String;Ljava/lang/String;)V"),
            &[
                JValue::Object(context),
                JValue::Int(number_of(record.terms())),
                JValue::Bool(record.is_unmetered),
                JValue::Long(to_bring),
                JValue::Long(to_send),
                JValue::Object(&title),
                JValue::Object(&channel),
            ],
        )?;
        Ok(())
    });
}

pub(crate) fn halt(id: Id, over: ReplySender<()>) {
    carrier::halt(id, over);
}

// A job that has not begun yet would start the process for nothing.
pub(crate) fn tidy(terms: Terms) {
    let under_way = Store::of_this_app().all_under_way();
    if jobs::is_attended(terms) || under_way.iter().any(|record| record.terms() == terms) {
        return;
    }
    JOB.with_context(|env, class, context| {
        let arguments = [JValue::Object(context), JValue::Int(number_of(terms))];
        let signature = jni_sig!("(Landroid/content/Context;I)V");
        env.call_static_method(class, jni_str!("cancel"), signature, &arguments)?;
        Ok(())
    });
}

fn number_of(terms: Terms) -> jint {
    jint::from(terms.has_title) | jint::from(terms.is_unmetered) << 1
}

fn terms_of(number: jint) -> Terms {
    Terms {
        has_title: number & 1 != 0,
        is_unmetered: number & 2 != 0,
    }
}

fn attend<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    app: JObject<'local>,
    terms: jint,
) -> Result<JString<'local>> {
    prepare_process(env, &app)?;
    let Some(told) = jobs::attend(&Store::of_this_app(), terms_of(terms)) else {
        return Ok(JString::null());
    };
    let thousandths = told.thousandths.map_or(-1, i32::from);
    env.new_string(format!("{thousandths} {}", told.title))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]
fn leave<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    terms: jint,
    is_offline: jboolean,
) -> Result<()> {
    jobs::leave(terms_of(terms), is_offline);
    Ok(())
}

fn stop<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    app: JObject<'local>,
    terms: jint,
) -> Result<()> {
    prepare_process(env, &app)?;
    jobs::stop(&Store::of_this_app(), terms_of(terms));
    Ok(())
}

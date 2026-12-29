//! `dev.aratu.refresh.RefreshJob`, which the system starts in a process that may have no app open.

use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aratu_android::{NativeClass, entry, prepare_process, text_array, text_of};
use aratu_ui::{Sender, is_unseen, listen_outside, run_unseen};
use jni::objects::{JClass, JObject, JObjectArray, JString, JValue};
use jni::sys::jlong;
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use crate::work::{self, LONGEST};
use crate::{Wake, aside};

static JOB: NativeClass = NativeClass::new(jni_str!("dev.aratu.refresh.RefreshJob"), || {
    const NATIVES: [NativeMethod; 1] = [native_method! {
        java_type = "dev.aratu.refresh.RefreshJob",
        static extern fn refresh(app: android.content.Context, said: JString[]),
    }];
    &NATIVES
});

static OPEN_APP: Mutex<Option<Sender<Wake>>> = Mutex::new(None);
static DONE: Mutex<Option<SyncSender<()>>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn prepare() {
    if !is_unseen() {
        *lock(&OPEN_APP) = listen_outside("refresh", |wake| {
            let done = lock(&DONE).take();
            work::came(wake, |_| drop(done));
        });
    }
}

// A job keeps the process awake, and has an app that is open do the work.
pub(crate) fn begin(wake: Wake, done: impl FnOnce() + 'static) {
    let words = wake.data.into_iter().flat_map(<[String; 2]>::from);
    let words: Vec<_> = words.collect();
    JOB.with_context(|env, class, context| {
        let words = text_array(env, &words)?;
        let signature = jni_sig!("(Landroid/content/Context;[Ljava/lang/String;)V");
        let arguments = [JValue::Object(context), JValue::Object(&words)];
        env.call_static_method(class, jni_str!("begin"), signature, &arguments)
            .map(drop)
    });
    done();
}

pub(crate) fn want(interval: Option<Duration>) {
    aside::want(interval, |wanted| match wanted {
        Some(interval) => refresh_every(interval),
        None => stop_refreshing(),
    });
}

fn refresh_every(interval: Duration) {
    let millis = jlong::try_from(interval.as_millis()).unwrap_or(jlong::MAX);
    JOB.with_context(|env, class, context| {
        let arguments = [JValue::Object(context), JValue::Long(millis)];
        let signature = jni_sig!("(Landroid/content/Context;J)V");
        env.call_static_method(class, jni_str!("every"), signature, &arguments)
            .map(drop)
    });
}

fn stop_refreshing() {
    JOB.with_context(|env, class, context| {
        let signature = jni_sig!("(Landroid/content/Context;)V");
        let arguments = [JValue::Object(context)];
        env.call_static_method(class, jni_str!("never"), signature, &arguments)
            .map(drop)
    });
}

fn is_done_by_the_open_app(wake: &Wake) -> bool {
    let open = lock(&OPEN_APP).clone();
    let Some(open) = open.filter(Sender::is_heard) else {
        return false;
    };
    let (done, is_done) = sync_channel(1);
    *lock(&DONE) = Some(done);
    open.send(wake.clone());
    let _ = is_done.recv_timeout(LONGEST);
    true
}

// The job waits for the end of this, and has one at a time.
fn refresh<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    app: JObject<'local>,
    said: JObjectArray<'local, JString<'local>>,
) -> errors::Result<()> {
    prepare_process(env, &app)?;
    let mut words = Vec::new();
    for index in 0..said.len(env)? {
        let word = said.get_element(env, index)?;
        words.push(text_of(env, &word)?.unwrap_or_default());
        env.delete_local_ref(word);
    }
    let mut words = words.into_iter();
    let data = std::iter::from_fn(|| words.next().zip(words.next())).collect();
    let wake = Wake { data };
    if !is_done_by_the_open_app(&wake)
        && let Some(run) = entry()
    {
        run_unseen(run, || work::work_for(wake), LONGEST);
    }
    Ok(())
}

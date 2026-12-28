//! `dev.aratu.location.PositionUpdates`, which tells what it finds on threads of the system.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use aratu_android::{
    NativeClass, PermissionState, permission_state, request_permissions, with_activity,
};
use aratu_system::Permission;
use aratu_ui::{Moment, ReplySender};
use jni::objects::{JClass, JObject, JValue};
use jni::refs::Global;
use jni::sys::{jdouble, jlong};
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use crate::news::News;
use crate::{Accuracy, Error, Place, Position};

const ROUGH: [&str; 1] = ["android.permission.ACCESS_COARSE_LOCATION"];
const EXACT: [&str; 1] = ["android.permission.ACCESS_FINE_LOCATION"];
static BOTH: [&str; 2] = [EXACT[0], ROUGH[0]];

const NATIVES: [NativeMethod; 2] = [
    native_method! {
        static fn moved(
            number: jlong,
            latitude: jdouble,
            longitude: jdouble,
            accuracy: jdouble,
            altitude: jdouble,
            speed: jdouble,
            course: jdouble,
            time: jlong,
        ),
    },
    native_method! {
        static fn turned_off(number: jlong),
    },
];

static POSITION_UPDATES: NativeClass =
    NativeClass::new(jni_str!("dev.aratu.location.PositionUpdates"), || &NATIVES);

static FOLLOWERS: Mutex<Vec<(jlong, Arc<News>)>> = Mutex::new(Vec::new());
static LAST_NUMBER: AtomicI64 = AtomicI64::new(0);

fn followers() -> MutexGuard<'static, Vec<(jlong, Arc<News>)>> {
    FOLLOWERS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tell(number: jlong, told: Result<Position, Error>) {
    let follower = followers().iter().find(|it| it.0 == number).cloned();
    if let Some((_, news)) = follower {
        news.tell(told);
    }
}

pub(crate) struct Updates {
    pub(crate) can_be_exact: bool,
    number: jlong,
    java: Option<Global<JObject<'static>>>,
}

impl Updates {
    pub(crate) fn start(accuracy: Accuracy, news: &Arc<News>) -> Self {
        let number = LAST_NUMBER.fetch_add(1, Ordering::Relaxed);
        followers().push((number, Arc::clone(news)));
        let java = POSITION_UPDATES.with(|env, class, activity| {
            let signature =
                jni_sig!("(Landroid/content/Context;JZ)Ldev/aratu/location/PositionUpdates;");
            let arguments = [
                JValue::Object(activity),
                JValue::Long(number),
                JValue::Bool(accuracy == Accuracy::Exact),
            ];
            let updates =
                env.call_static_method(class, jni_str!("start"), signature, &arguments)?;
            env.new_global_ref(updates.l()?)
        });
        Self {
            can_be_exact: permission_state(&EXACT) == PermissionState::Granted,
            number,
            java,
        }
    }
}

impl Drop for Updates {
    fn drop(&mut self) {
        followers().retain(|(number, _)| *number != self.number);
        if let Some(java) = &self.java {
            with_activity(|env, _| {
                env.call_method(java, jni_str!("stop"), jni_sig!("()V"), &[])
                    .map(drop)
            });
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "JNI adds two of its own")]
#[expect(clippy::unnecessary_wraps, reason = "as `native_method!` calls it")]
fn moved<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jlong,
    latitude: jdouble,
    longitude: jdouble,
    accuracy: jdouble,
    altitude: jdouble,
    speed: jdouble,
    course: jdouble,
    time: jlong,
) -> errors::Result<()> {
    let if_known = |number: jdouble| (!number.is_nan()).then_some(number);
    if let Some(accuracy) = if_known(accuracy) {
        let position = Position {
            place: Place::new(latitude, longitude),
            accuracy,
            altitude: if_known(altitude),
            speed: if_known(speed),
            course: if_known(course),
            time: Moment::from_unix_millis(time),
        };
        tell(number, Ok(position));
    }
    Ok(())
}

#[expect(clippy::unnecessary_wraps, reason = "as `native_method!` calls it")]
fn turned_off<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jlong,
) -> errors::Result<()> {
    tell(number, Err(Error::TurnedOff));
    Ok(())
}

// Who tells only the part of the town has given what is needed.
pub(crate) fn permission() -> Permission {
    match permission_state(&ROUGH) {
        PermissionState::Undecided => Permission::Undecided,
        PermissionState::Granted => Permission::Granted,
        PermissionState::Denied => Permission::Denied,
    }
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    request_permissions(&BOTH, || sender.send(()));
}

pub(crate) fn is_turned_on() -> bool {
    let is_on = POSITION_UPDATES.with(|env, class, activity| {
        let signature = jni_sig!("(Landroid/content/Context;)Z");
        let arguments = [JValue::Object(activity)];
        env.call_static_method(class, jni_str!("isTurnedOn"), signature, &arguments)?
            .z()
    });
    is_on.unwrap_or(true)
}

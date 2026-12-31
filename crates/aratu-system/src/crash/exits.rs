//! What Android says of how the last process of the app ended.

use aratu_android::with_context;
use aratu_ui::Moment;
#[cfg(feature = "updates")]
use jni::objects::JByteArray;
use jni::objects::{JObject, JValue};
use jni::{Env, errors, jni_sig, jni_str};

use super::facts::{facts, with_update};
use super::java::{long, number, object, text};
use super::{Crash, without_a_panic};

const MOST: i32 = 8;
const IN_SIGHT: i32 = 200;

const SIGNALED: i32 = 2;
const LOW_MEMORY: i32 = 3;
const BROKE_IN_JAVA: i32 = 4;
const BROKE_IN_NATIVE_CODE: i32 = 5;
const NO_ANSWER: i32 = 6;

#[cfg(feature = "updates")]
const OF_AN_UPDATE: &str = "aratu update ";

struct Exit {
    at: Moment,
    reason: i32,
    status: i32,
    importance: i32,
    update: Option<u32>,
}

pub(super) fn last() -> Option<Crash> {
    let exit = with_context(last_exit).flatten()?;
    let (said, facts) = (exit.said()?, facts());
    let version = with_update(&facts.version, exit.update);
    let system = facts.system.clone();
    Some(without_a_panic(exit.at, version, system, &said))
}

impl Exit {
    // The system also ends an app that nobody sees, and its user does. Neither is an error.
    fn said(&self) -> Option<String> {
        let is_in_sight = self.importance <= IN_SIGHT;
        Some(match self.reason {
            BROKE_IN_JAVA => "an exception in Java".into(),
            BROKE_IN_NATIVE_CODE => format!("signal {} in native code", self.status),
            NO_ANSWER => "it did not answer".into(),
            LOW_MEMORY if is_in_sight => "no memory was left".into(),
            SIGNALED if is_in_sight => format!("signal {} from the system", self.status),
            _ => return None,
        })
    }
}

fn last_exit(env: &mut Env, context: &JObject) -> errors::Result<Option<Exit>> {
    let system = system_of_activities(env, context)?;
    let ask = jni_str!("getHistoricalProcessExitReasons");
    let signature = jni_sig!("(Ljava/lang/String;II)Ljava/util/List;");
    let of_the_app = JObject::null();
    let which = [
        JValue::Object(&of_the_app),
        JValue::Int(0),
        JValue::Int(MOST),
    ];
    let exits = object(env, &system, ask, signature, &which)?;
    let own_name = text(env, context, jni_str!("getPackageName"))?;
    for at in 0..number(env, &exits, jni_str!("size"))? {
        let signature = jni_sig!("(I)Ljava/lang/Object;");
        let exit = object(env, &exits, jni_str!("get"), signature, &[JValue::Int(at)])?;
        if text(env, &exit, jni_str!("getProcessName"))? == own_name {
            return Ok(Some(Exit {
                at: Moment::from_unix_millis(long(env, &exit, jni_str!("getTimestamp"))?),
                reason: number(env, &exit, jni_str!("getReason"))?,
                status: number(env, &exit, jni_str!("getStatus"))?,
                importance: number(env, &exit, jni_str!("getImportance"))?,
                update: update_of(env, &exit)?,
            }));
        }
    }
    Ok(None)
}

fn system_of_activities<'local>(
    env: &mut Env<'local>,
    context: &JObject,
) -> errors::Result<JObject<'local>> {
    let name = env.new_string("activity")?;
    let ask = jni_str!("getSystemService");
    let signature = jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;");
    object(env, context, ask, signature, &[JValue::Object(&name)])
}

#[cfg(feature = "updates")]
pub(super) fn note_update(number: u32) {
    let note = format!("{OF_AN_UPDATE}{number}");
    let _is_noted = with_context(|env, context| {
        let system = system_of_activities(env, context)?;
        let note = env.byte_array_from_slice(note.as_bytes())?;
        let (tell, signature) = (jni_str!("setProcessStateSummary"), jni_sig!("([B)V"));
        env.call_method(&system, tell, signature, &[JValue::Object(&note)])
            .map(drop)
    });
}

#[cfg(feature = "updates")]
fn update_of(env: &mut Env, exit: &JObject) -> errors::Result<Option<u32>> {
    let ask = jni_str!("getProcessStateSummary");
    let note = object(env, exit, ask, jni_sig!("()[B"), &[])?;
    if note.is_null() {
        return Ok(None);
    }
    let note = env.cast_local::<JByteArray>(note)?;
    let note = env.convert_byte_array(&note)?;
    let number = str::from_utf8(&note)
        .ok()
        .and_then(|note| note.strip_prefix(OF_AN_UPDATE));
    Ok(number.and_then(|number| number.parse().ok()))
}

#[cfg(not(feature = "updates"))]
#[expect(clippy::unnecessary_wraps, reason = "an app with updates asks Java")]
fn update_of(_: &mut Env, _: &JObject) -> errors::Result<Option<u32>> {
    Ok(None)
}

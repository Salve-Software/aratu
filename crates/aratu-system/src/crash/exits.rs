//! What Android says of how the last process of the app ended.

use aratu_android::with_context;
use aratu_ui::Moment;
use jni::objects::{JObject, JValue};
use jni::{Env, errors, jni_sig, jni_str};

use super::facts::facts;
use super::java::{long, number, object, text};
use super::{Crash, without_a_panic};

const MOST: i32 = 8;
const IN_SIGHT: i32 = 200;

const SIGNALED: i32 = 2;
const LOW_MEMORY: i32 = 3;
const BROKE_IN_JAVA: i32 = 4;
const BROKE_IN_NATIVE_CODE: i32 = 5;
const NO_ANSWER: i32 = 6;

struct Exit {
    at: Moment,
    reason: i32,
    status: i32,
    importance: i32,
}

pub(super) fn last() -> Option<Crash> {
    let exit = with_context(last_exit).flatten()?;
    let (said, facts) = (exit.said()?, facts());
    let (version, system) = (facts.version.clone(), facts.system.clone());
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
    let name = env.new_string("activity")?;
    let ask = jni_str!("getSystemService");
    let signature = jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;");
    let system = object(env, context, ask, signature, &[JValue::Object(&name)])?;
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
            }));
        }
    }
    Ok(None)
}

//! Touches, the wheel and keys, from Java.

use jni::Env;
use jni::errors::Result;
use jni::objects::{JFloatArray, JIntArray, JLongArray, JObject};
use jni::sys::{jboolean, jfloat, jint, jlong};

use super::{tell, tell_now};
use crate::bridge::NANOS_PER_MILLI;
use crate::choreographer::instant;
use crate::events::Event;
use crate::input::{InputEvent, KeyPress, Keycode, Touch, TouchAction, TouchPointer, Wheel};
use crate::native_views::{ReturnedTouch, TouchPhase};

// The numbers of `InputReader`: what it tells of a finger now, and of one at an earlier time.
const VALUES_NOW: usize = 4;
const VALUES_BEFORE: usize = 2;

#[expect(clippy::too_many_arguments, reason = "it is called from Java")]
pub(super) fn touched<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    action: jint,
    device: jint,
    source: jint,
    down_time_millis: jlong,
    ids: JIntArray<'local>,
    times: JLongArray<'local>,
    values: JFloatArray<'local>,
) -> Result<()> {
    let mut finger_ids = vec![0; ids.len(env)?];
    ids.get_region(env, 0, &mut finger_ids)?;
    let mut time_values = vec![0; times.len(env)?];
    times.get_region(env, 0, &mut time_values)?;
    let mut numbers = vec![0.0; values.len(env)?];
    values.get_region(env, 0, &mut numbers)?;
    let (now, before) = numbers.split_at(finger_ids.len() * VALUES_NOW);
    let pointers = finger_ids.iter().zip(now.chunks_exact(VALUES_NOW));
    let pointers = pointers.map(|(id, values)| TouchPointer {
        id: *id,
        x: values[0],
        y: values[1],
        pressure: values[2],
        size: values[3],
    });
    let touch = Touch {
        action,
        device,
        source,
        down_time_millis,
        time_nanos: time_values.remove(0),
        pointers: pointers.collect(),
        earlier_times: time_values,
        earlier_places: before.as_chunks::<VALUES_BEFORE>().0.to_vec(),
    };
    tell_now(env, &app, Event::Input(InputEvent::Touched(touch)))
}

pub(super) fn wheel_turned<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    x: jfloat,
    y: jfloat,
    across: jfloat,
    down: jfloat,
    time: jlong,
) -> Result<()> {
    let wheel = Wheel {
        at: [x, y],
        turned: [across, down],
        time: instant(time),
    };
    tell_now(env, &app, Event::Input(InputEvent::WheelTurned(wheel)))
}

pub(super) fn key_pressed<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    code: jint,
    character: jint,
    has_shift: jboolean,
    has_alt: jboolean,
    has_control: jboolean,
) -> Result<()> {
    let press = KeyPress {
        code: Keycode::from(code),
        character: char::from_u32(character as u32).filter(|typed| *typed != '\0'),
        has_shift,
        has_alt,
        has_control,
    };
    tell_now(env, &app, Event::Input(InputEvent::KeyPressed(press)))
}

pub(super) fn touch_returned<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    action: jint,
    finger: jint,
    time_millis: jlong,
    x: jfloat,
    y: jfloat,
) -> Result<()> {
    let phase = match TouchAction::of(action) {
        Some(TouchAction::Down { .. }) => TouchPhase::Down,
        Some(TouchAction::Up { .. }) => TouchPhase::Up,
        Some(TouchAction::Moved) => TouchPhase::Move,
        Some(TouchAction::Cancelled) | None => TouchPhase::Cancel,
    };
    let touch = ReturnedTouch {
        phase,
        finger: finger as u32,
        at: [x, y],
        time: instant(time_millis * NANOS_PER_MILLI),
    };
    tell(env, &app, Event::TouchReturned(touch))
}

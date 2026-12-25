//! The implementation of the methods of `Native`, in Java.
#![expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]

use std::time::Duration;

use jni::objects::{JClass, JFloatArray, JIntArray, JLongArray, JObject, JString};
use jni::refs::LoaderContext;
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{Env, NativeMethod, jni_str, native_method};

use crate::activity;
use crate::bridge::NANOS_PER_MILLI;
use crate::choreographer::instant;
use crate::events::{self, AccessAction, EditorState, Event, KeyboardMotion};
use crate::input::MotionAction;
use crate::native_views::{ReturnedTouch, TouchPhase};

// The numbers of `AccessView`, from which on an action is one of the element's own.
const FIRST_NAMED_ACTION: jint = 7;

const NATIVES: [NativeMethod; 21] = [
    native_method! {
        static fn insets_changed(insets: jint[], bottom_bar: jint),
    },
    native_method! {
        static fn keyboard_moving(insets: jint[], times: jlong[], curve: jfloat[]),
    },
    native_method! {
        static fn present_keyboard_frame(vsync: jlong),
    },
    native_method! {
        static fn text_edited(
            text: JString,
            anchor: jint,
            cursor: jint,
            composing_start: jint,
            composing_end: jint,
        ),
    },
    native_method! {
        static fn text_submitted(),
    },
    native_method! {
        static fn focus_lost(),
    },
    native_method! {
        static fn menu_closed(),
    },
    native_method! {
        static fn back_started(edge: jint, y: jfloat),
    },
    native_method! {
        static fn keyboard_back_started(),
    },
    native_method! {
        static fn keyboard_back_ended(),
    },
    native_method! {
        static fn back_progressed(progress: jfloat, y: jfloat),
    },
    native_method! {
        static fn back_cancelled(),
    },
    native_method! {
        static fn back_invoked(),
    },
    native_method! {
        static fn memory_low(),
    },
    native_method! {
        static fn link_opened(link: JString),
    },
    native_method! {
        static fn accessibility_changed(enabled: jboolean),
    },
    native_method! {
        static fn accessibility_action(id: jint, action: jint, text: JString),
    },
    native_method! {
        static fn focus_ring_changed(id: jint, color: jint, width: jint),
    },
    native_method! {
        static fn native_view_drawn(serial: jlong),
    },
    native_method! {
        static fn touch_returned(
            action: jint,
            finger: jint,
            time_millis: jlong,
            x: jfloat,
            y: jfloat,
        ),
    },
    native_method! {
        static fn run_task(argument: JObject, task: jlong),
    },
];

pub(crate) fn register(env: &mut Env, activity: &JObject) -> jni::errors::Result<()> {
    let loader = LoaderContext::FromObject(activity);
    let class = loader.load_class(env, jni_str!("dev.aratu.Native"), true)?;
    // SAFETY: `native_method!` checks each signature, and the class declares these methods.
    unsafe { env.register_native_methods(&class, &NATIVES) }
}

fn insets_changed<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    insets: JIntArray<'local>,
    bottom_bar: jint,
) -> jni::errors::Result<()> {
    let mut sides = [0; 4];
    insets.get_region(env, 0, &mut sides)?;
    events::push(Event::InsetsChanged(sides, bottom_bar));
    Ok(())
}

fn keyboard_moving<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    insets: JIntArray<'local>,
    times: JLongArray<'local>,
    curve: JFloatArray<'local>,
) -> jni::errors::Result<()> {
    let mut inset_values = [0; 3];
    insets.get_region(env, 0, &mut inset_values)?;
    let mut time_values = [0; 3];
    times.get_region(env, 0, &mut time_values)?;
    let mut points = vec![0.0; curve.len(env)?];
    curve.get_region(env, 0, &mut points)?;
    let [from, to, min_inset] = inset_values;
    let [start, duration, refresh_period] = time_values;
    events::push(Event::KeyboardMoving(KeyboardMotion {
        from,
        to: (to >= 0).then_some(to),
        min_inset,
        start: (start != 0).then(|| instant(start)),
        duration: duration_of(duration),
        refresh_period: duration_of(refresh_period),
        curve: points,
    }));
    Ok(())
}

fn duration_of(nanos: jlong) -> Duration {
    Duration::from_nanos(nanos.max(0).unsigned_abs())
}

fn present_keyboard_frame<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    vsync: jlong,
) -> jni::errors::Result<()> {
    events::present_keyboard_frame((vsync != 0).then(|| instant(vsync)));
    Ok(())
}

fn text_edited<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
    anchor: jint,
    cursor: jint,
    composing_start: jint,
    composing_end: jint,
) -> jni::errors::Result<()> {
    let composing = [composing_start, composing_end];
    let is_composing = composing.iter().all(|offset| *offset >= 0);
    events::push(Event::TextEdited(EditorState {
        text: text.try_to_string(env)?,
        selection: [anchor, cursor],
        composing: is_composing.then_some(composing),
    }));
    Ok(())
}

fn text_submitted<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<()> {
    events::push(Event::TextSubmitted);
    Ok(())
}

fn focus_lost<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    events::push(Event::FocusLost);
    Ok(())
}

fn menu_closed<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    events::push(Event::MenuClosed);
    Ok(())
}

fn back_started<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    edge: jint,
    y: jfloat,
) -> jni::errors::Result<()> {
    events::push(Event::BackStarted { edge, y });
    Ok(())
}

fn keyboard_back_started<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<()> {
    events::push(Event::KeyboardBackStarted);
    Ok(())
}

fn keyboard_back_ended<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<()> {
    events::push(Event::KeyboardBackEnded);
    Ok(())
}

fn back_progressed<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    progress: jfloat,
    y: jfloat,
) -> jni::errors::Result<()> {
    events::push(Event::BackProgressed { progress, y });
    Ok(())
}

fn back_cancelled<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<()> {
    events::push(Event::BackCancelled);
    Ok(())
}

fn back_invoked<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    events::push(Event::BackInvoked);
    Ok(())
}

fn memory_low<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    events::push(Event::MemoryLow);
    Ok(())
}

fn link_opened<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    link: JString<'local>,
) -> jni::errors::Result<()> {
    events::push(Event::LinkOpened(link.try_to_string(env)?));
    Ok(())
}

fn accessibility_changed<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    enabled: jboolean,
) -> jni::errors::Result<()> {
    events::push(Event::AccessibilityChanged { enabled });
    Ok(())
}

fn accessibility_action<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jint,
    action: jint,
    text: JString<'local>,
) -> jni::errors::Result<()> {
    let action = match action {
        0 => AccessAction::Activate,
        1 => AccessAction::ScrollBackward,
        2 => AccessAction::ScrollForward,
        3 => AccessAction::Reveal,
        4 => AccessAction::SetText(text.try_to_string(env)?),
        5 => AccessAction::Increment,
        6 => AccessAction::Decrement,
        named => match usize::try_from(named - FIRST_NAMED_ACTION) {
            Ok(index) => AccessAction::Named(index),
            Err(_) => return Ok(()),
        },
    };
    events::push(Event::AccessibilityAction { id, action });
    Ok(())
}

fn focus_ring_changed<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jint,
    color: jint,
    width: jint,
) -> jni::errors::Result<()> {
    events::push(Event::FocusRingChanged { id, color, width });
    Ok(())
}

fn native_view_drawn<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    serial: jlong,
) -> jni::errors::Result<()> {
    events::push(Event::NativeViewDrawn { serial });
    Ok(())
}

fn touch_returned<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    action: jint,
    finger: jint,
    time_millis: jlong,
    x: jfloat,
    y: jfloat,
) -> jni::errors::Result<()> {
    let phase = match MotionAction::from(action as u32) {
        MotionAction::Down | MotionAction::PointerDown => TouchPhase::Down,
        MotionAction::Up | MotionAction::PointerUp => TouchPhase::Up,
        MotionAction::Move => TouchPhase::Move,
        _ => TouchPhase::Cancel,
    };
    events::push(Event::TouchReturned(ReturnedTouch {
        phase,
        finger: finger as u32,
        at: [x, y],
        time: instant(time_millis * NANOS_PER_MILLI),
    }));
    Ok(())
}

fn run_task<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    argument: JObject<'local>,
    task: jlong,
) -> jni::errors::Result<()> {
    activity::run_task(env, &argument, task)
}

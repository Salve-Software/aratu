//! The implementation of the methods of `Native`, in Java.

mod input;

use std::ffi::c_void;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use jni::errors::{Result, ThrowRuntimeExAndDefault};
use jni::ids::JFieldID;
use jni::objects::{JByteArray, JClass, JFloatArray, JIntArray, JLongArray, JObject, JString};
use jni::signature::{Primitive, ReturnType};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{Env, EnvUnowned, NativeMethod, jni_sig, jni_str, native_method};

use crate::activity;
use crate::choreographer::instant;
use crate::events::{
    AccessAction, ActivityEvent, BackEvent, EditorState, Event, KeyboardMotion, WindowEvent,
};
use crate::inbox::{Configuration, Inbox};
use crate::window::Window;
use crate::{context, turns};
use input::{key_pressed, touch_returned, touched, wheel_turned};

const MEDIUM_DPI: f32 = 160.0;
const MOST_WEIGHT: jint = 1_000;
// The numbers of `AccessView`, from which on an action is one of the element's own.
const FIRST_NAMED_ACTION: jint = 7;

const _: NativeMethod = native_method! {
    java_type = "dev.aratu.Native",
    static extern fn open(
        activity: android.app.Activity,
        delegate: dev.aratu.AratuDelegate,
        saved_state: jbyte[],
        is_on_main_thread: jboolean,
    ) -> jlong,
};

const NATIVES: [NativeMethod; 41] = [
    native_method! { static fn take_turn(app: jlong) },
    native_method! { static fn share_a_thread() -> jboolean },
    native_method! { static fn run_task(argument: JObject, task: jlong) },
    native_method! { fn was_replaced() -> jboolean },
    native_method! { fn started() },
    native_method! { fn resumed() },
    native_method! { fn paused() },
    native_method! { fn stopped() },
    native_method! { fn destroyed() },
    native_method! { fn save_state() -> jbyte[] },
    native_method! {
        fn configuration_changed(density: jint, is_dark: jboolean, font_scale: jfloat)
    },
    native_method! {
        fn preferences_changed(
            added_weight: jint,
            removes_animations: jboolean,
            has_more_contrast: jboolean,
        )
    },
    native_method! { fn memory_low() },
    native_method! {
        fn surface_created(surface: android.view.Surface, parent: android.view.Surface)
    },
    native_method! {
        fn surface_changed(surface: android.view.Surface, parent: android.view.Surface)
    },
    native_method! { fn surface_redraw_needed() },
    native_method! { fn surface_destroyed() },
    native_method! {
        fn touched(
            action: jint,
            device: jint,
            source: jint,
            down_time_millis: jlong,
            ids: jint[],
            times: jlong[],
            values: jfloat[],
        )
    },
    native_method! {
        fn wheel_turned(x: jfloat, y: jfloat, across: jfloat, down: jfloat, time: jlong)
    },
    native_method! {
        fn key_pressed(
            code: jint,
            character: jint,
            has_shift: jboolean,
            has_alt: jboolean,
            has_control: jboolean,
        )
    },
    native_method! { fn insets_changed(insets: jint[], bottom_bar: jint) },
    native_method! { fn keyboard_moving(insets: jint[], times: jlong[], curve: jfloat[]) },
    native_method! { fn present_keyboard_frame(vsync: jlong) },
    native_method! {
        fn text_edited(
            number: jint,
            text: JString,
            anchor: jint,
            cursor: jint,
            composing_start: jint,
            composing_end: jint,
        )
    },
    native_method! { fn field_filled(number: jint, text: JString) },
    native_method! { fn text_submitted() },
    native_method! { fn focus_lost() },
    native_method! { fn menu_closed() },
    native_method! { fn back_started(edge: jint, y: jfloat) },
    native_method! { fn keyboard_back_started() },
    native_method! { fn keyboard_back_ended() },
    native_method! { fn back_progressed(progress: jfloat, y: jfloat) },
    native_method! { fn back_cancelled() },
    native_method! { fn back_invoked() },
    native_method! { fn link_opened(link: JString) },
    native_method! { fn accessibility_changed(enabled: jboolean) },
    native_method! { fn accessibility_action(id: jint, action: jint, text: JString) },
    native_method! { fn focus_ring_changed(id: jint, color: jint, width: jint) },
    native_method! { fn native_view_drawn(serial: jlong) },
    native_method! {
        fn native_field_shown(view: jint, left: jint, top: jint, right: jint, bottom: jint)
    },
    native_method! {
        fn touch_returned(action: jint, finger: jint, time_millis: jlong, x: jfloat, y: jfloat)
    },
];

static NUMBER: OnceLock<JFieldID> = OnceLock::new();

fn open<'local>(
    env: &mut Env<'local>,
    class: JClass<'local>,
    activity: JObject<'local>,
    delegate: JObject<'local>,
    saved_state: JByteArray<'local>,
    is_on_main_thread: jboolean,
) -> Result<jlong> {
    context::prepare_process(env, &activity)?;
    if NUMBER.get().is_none() {
        // SAFETY: `native_method!` checks each signature, and the class declares these methods.
        unsafe { env.register_native_methods(&class, &NATIVES)? };
        turns::find_methods(env, &class)?;
        let _ = NUMBER.set(env.get_field_id(&class, jni_str!("number"), jni_sig!("J"))?);
    }
    let saved = if saved_state.is_null() {
        None
    } else {
        Some(env.convert_byte_array(&saved_state)?)
    };
    let (activity, delegate) = (env.new_global_ref(activity)?, env.new_global_ref(delegate)?);
    let number = Inbox::open(activity, delegate, saved, is_on_main_thread);
    Ok(number.expect("descriptors for the app"))
}

fn inbox_of(env: &mut Env, app: &JObject) -> Result<Option<Arc<Inbox>>> {
    let Some(field) = NUMBER.get() else {
        return Ok(None);
    };
    let kind = ReturnType::Primitive(Primitive::Long);
    // SAFETY: the field is a `long` of this class.
    let number = unsafe { env.get_field_unchecked(app, field, kind)? };
    Ok(Inbox::numbered(number.j()?))
}

fn tell(env: &mut Env, app: &JObject, event: Event) -> Result<()> {
    if let Some(inbox) = inbox_of(env, app)? {
        inbox.push(event);
    }
    Ok(())
}

// An app on this thread has its turn before this returns, unless it is in the middle of one.
fn tell_now(env: &mut Env, app: &JObject, event: Event) -> Result<()> {
    let Some(inbox) = inbox_of(env, app)? else {
        return Ok(());
    };
    if turns::is_of_this_thread(&inbox) {
        inbox.add(event);
        turns::take_turn(env, inbox.number)
    } else {
        inbox.push(event);
        Ok(())
    }
}

macro_rules! tells {
    ($($name:ident => $event:expr;)*) => {
        $(fn $name<'local>(env: &mut Env<'local>, app: JObject<'local>) -> Result<()> {
            tell(env, &app, $event)
        })*
    };
}

tells! {
    started => Event::Activity(ActivityEvent::Started);
    paused => Event::Activity(ActivityEvent::Paused);
    stopped => Event::Activity(ActivityEvent::Stopped);
    memory_low => Event::MemoryLow;
    text_submitted => Event::TextSubmitted;
    focus_lost => Event::FocusLost;
    menu_closed => Event::MenuClosed;
    keyboard_back_started => Event::Back(BackEvent::KeyboardStarted);
    keyboard_back_ended => Event::Back(BackEvent::KeyboardEnded);
    back_cancelled => Event::Back(BackEvent::Cancelled);
    back_invoked => Event::Back(BackEvent::Invoked);
}

fn take_turn<'local>(env: &mut Env<'local>, _class: JClass<'local>, app: jlong) -> Result<()> {
    turns::take_turn(env, app)
}

#[expect(clippy::unnecessary_wraps, reason = "Java calls it as the others")]
fn share_a_thread<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> Result<jboolean> {
    Ok(cfg!(feature = "hosted"))
}

fn run_task<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    argument: JObject<'local>,
    task: jlong,
) -> Result<()> {
    activity::run_task(env, &argument, task)
}

fn was_replaced<'local>(env: &mut Env<'local>, app: JObject<'local>) -> Result<jboolean> {
    Ok(inbox_of(env, &app)?.is_some_and(|inbox| inbox.was_replaced()))
}

fn resumed<'local>(env: &mut Env<'local>, app: JObject<'local>) -> Result<()> {
    if let Some(inbox) = inbox_of(env, &app)? {
        inbox.come_to_front();
        inbox.push(Event::Activity(ActivityEvent::Resumed));
    }
    Ok(())
}

fn destroyed<'local>(env: &mut Env<'local>, app: JObject<'local>) -> Result<()> {
    if let Some(inbox) = inbox_of(env, &app)? {
        inbox.lose_window();
        tell_now(env, &app, Event::Activity(ActivityEvent::Destroyed))?;
        inbox.close();
    }
    Ok(())
}

fn save_state<'local>(env: &mut Env<'local>, app: JObject<'local>) -> Result<JByteArray<'local>> {
    let Some(inbox) = inbox_of(env, &app)? else {
        return Ok(JByteArray::null());
    };
    inbox.await_state();
    tell_now(env, &app, Event::Activity(ActivityEvent::StateNeeded))?;
    match inbox.awaited_state() {
        Some(state) => env.byte_array_from_slice(&state),
        None => Ok(JByteArray::null()),
    }
}

fn configuration_changed<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    density: jint,
    is_dark: jboolean,
    font_scale: jfloat,
) -> Result<()> {
    if let Some(inbox) = inbox_of(env, &app)? {
        inbox.configure(|now| Configuration {
            display_scale: density as f32 / MEDIUM_DPI,
            is_dark,
            font_scale,
            ..now
        });
    }
    Ok(())
}

fn preferences_changed<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    added_weight: jint,
    removes_animations: jboolean,
    has_more_contrast: jboolean,
) -> Result<()> {
    if let Some(inbox) = inbox_of(env, &app)? {
        inbox.configure(|now| Configuration {
            added_weight: added_weight.clamp(-MOST_WEIGHT, MOST_WEIGHT) as i16,
            removes_animations,
            has_more_contrast,
            ..now
        });
    }
    Ok(())
}

fn surface_created<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    surface: JObject<'local>,
    parent: JObject<'local>,
) -> Result<()> {
    surface_changed(env, app, surface, parent)
}

fn surface_changed<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    surface: JObject<'local>,
    parent: JObject<'local>,
) -> Result<()> {
    let Some(inbox) = inbox_of(env, &app)? else {
        return Ok(());
    };
    let Some(window) = Window::from_surfaces(env, &surface, &parent) else {
        return Ok(());
    };
    if inbox.has_window(&window) {
        return tell_now(env, &app, Event::Window(WindowEvent::Resized));
    }
    lose_window(env, &app, &inbox)?;
    inbox.set_window(window);
    tell_now(env, &app, Event::Window(WindowEvent::Came))
}

fn lose_window(env: &mut Env, app: &JObject, inbox: &Inbox) -> Result<()> {
    if inbox.lose_window().is_some() {
        tell_now(env, app, Event::Window(WindowEvent::Went))?;
    }
    Ok(())
}

fn surface_redraw_needed<'local>(env: &mut Env<'local>, app: JObject<'local>) -> Result<()> {
    tell_now(env, &app, Event::Window(WindowEvent::RedrawNeeded))
}

fn surface_destroyed<'local>(env: &mut Env<'local>, app: JObject<'local>) -> Result<()> {
    if let Some(inbox) = inbox_of(env, &app)? {
        lose_window(env, &app, &inbox)?;
    }
    Ok(())
}

fn insets_changed<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    insets: JIntArray<'local>,
    bottom_bar: jint,
) -> Result<()> {
    let mut sides = [0; 4];
    insets.get_region(env, 0, &mut sides)?;
    tell(env, &app, Event::InsetsChanged(sides, bottom_bar))
}

fn keyboard_moving<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    insets: JIntArray<'local>,
    times: JLongArray<'local>,
    curve: JFloatArray<'local>,
) -> Result<()> {
    let mut inset_values = [0; 3];
    insets.get_region(env, 0, &mut inset_values)?;
    let mut time_values = [0; 3];
    times.get_region(env, 0, &mut time_values)?;
    let mut points = vec![0.0; curve.len(env)?];
    curve.get_region(env, 0, &mut points)?;
    let [from, to, min_inset] = inset_values;
    let [start, duration, refresh_period] = time_values;
    let motion = KeyboardMotion {
        from,
        to: (to >= 0).then_some(to),
        min_inset,
        start: (start != 0).then(|| instant(start)),
        duration: duration_of(duration),
        refresh_period: duration_of(refresh_period),
        curve: points,
    };
    tell(env, &app, Event::KeyboardMoving(motion))
}

fn duration_of(nanos: jlong) -> Duration {
    Duration::from_nanos(nanos.max(0).unsigned_abs())
}

fn present_keyboard_frame<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    vsync: jlong,
) -> Result<()> {
    if let Some(inbox) = inbox_of(env, &app)? {
        inbox.show_keyboard_frame((vsync != 0).then(|| instant(vsync)));
    }
    Ok(())
}

#[expect(clippy::too_many_arguments, reason = "JNI adds two of its own")]
fn text_edited<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    number: jint,
    text: JString<'local>,
    anchor: jint,
    cursor: jint,
    composing_start: jint,
    composing_end: jint,
) -> Result<()> {
    let composing = [composing_start, composing_end];
    let is_composing = composing.iter().all(|offset| *offset >= 0);
    let state = EditorState {
        number,
        text: text.try_to_string(env)?,
        selection: [anchor, cursor],
        composing: is_composing.then_some(composing),
    };
    tell(env, &app, Event::TextEdited(state))
}

fn field_filled<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    number: jint,
    text: JString<'local>,
) -> Result<()> {
    let text = text.try_to_string(env)?;
    let number = number.unsigned_abs();
    tell(env, &app, Event::FieldFilled { number, text })
}

fn back_started<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    edge: jint,
    y: jfloat,
) -> Result<()> {
    tell(env, &app, Event::Back(BackEvent::Started { edge, y }))
}

fn back_progressed<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    progress: jfloat,
    y: jfloat,
) -> Result<()> {
    tell(
        env,
        &app,
        Event::Back(BackEvent::Progressed { progress, y }),
    )
}

fn link_opened<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    link: JString<'local>,
) -> Result<()> {
    let link = link.try_to_string(env)?;
    tell(env, &app, Event::LinkOpened(link))
}

fn accessibility_changed<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    enabled: jboolean,
) -> Result<()> {
    tell(env, &app, Event::AccessibilityChanged { enabled })
}

fn accessibility_action<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    id: jint,
    action: jint,
    text: JString<'local>,
) -> Result<()> {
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
    tell(env, &app, Event::AccessibilityAction { id, action })
}

fn focus_ring_changed<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    id: jint,
    color: jint,
    width: jint,
) -> Result<()> {
    tell(env, &app, Event::FocusRingChanged { id, color, width })
}

fn native_view_drawn<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    serial: jlong,
) -> Result<()> {
    tell(env, &app, Event::NativeViewDrawn { serial })
}

fn native_field_shown<'local>(
    env: &mut Env<'local>,
    app: JObject<'local>,
    view: jint,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
) -> Result<()> {
    let sides = [left, top, right, bottom];
    let view = view.unsigned_abs();
    tell(env, &app, Event::NativeFieldShown { view, sides })
}

/// Runs the app of an activity on this thread, for `on_run!`. Both pointers are those that Java
/// gives to a method of `Native`.
#[doc(hidden)]
pub unsafe fn run_app(env: *mut c_void, app: *mut c_void, run: impl FnOnce()) {
    // SAFETY: the caller has it from Java, for this call.
    let mut env = unsafe { EnvUnowned::from_raw(env.cast()) };
    let ran = env.with_env(|env| -> Result<()> {
        // SAFETY: as above.
        let app = unsafe { JObject::from_raw(env, app.cast()) };
        match inbox_of(env, &app)? {
            Some(inbox) => inbox.run_app(env, run),
            None => Ok(()),
        }
    });
    ran.resolve::<ThrowRuntimeExAndDefault>();
}

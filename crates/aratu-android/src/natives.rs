//! The methods of `Native`, in Java, by which the activity says what it hears.

use std::time::Duration;

use jni::objects::{JClass, JFloatArray, JIntArray, JLongArray, JObject, JString};
use jni::refs::LoaderContext;
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{Env, NativeMethod, jni_str, native_method};

use crate::choreographer::instant;
use crate::heard::{self, Edit, Event, Way, hear};
use crate::native_views;

const NATIVES: [NativeMethod; 17] = [
    native_method! {
        static fn edges_changed(left: jint, top: jint, right: jint, bottom: jint),
    },
    native_method! {
        static fn edges_slide(ends: jint[], times: jlong[], curve: jfloat[]),
    },
    native_method! {
        static fn show_frame(refresh: jlong),
    },
    native_method! {
        static fn edited(content: JString, anchor: jint, cursor: jint, from: jint, to: jint),
    },
    native_method! {
        static fn submitted(),
    },
    native_method! {
        static fn went_back(),
    },
    native_method! {
        static fn back_started(),
    },
    native_method! {
        static fn back_moved(progress: jfloat),
    },
    native_method! {
        static fn back_cancelled(),
    },
    native_method! {
        static fn short_of_memory(),
    },
    native_method! {
        static fn menu_closed(),
    },
    native_method! {
        static fn reading(on: jboolean),
    },
    native_method! {
        static fn asked(number: jint, action: jint, text: JString),
    },
    native_method! {
        static fn marked(number: jint, color: jint, width: jint),
    },
    native_method! {
        static fn opened(link: JString),
    },
    native_method! {
        static fn run(activity: JObject, task: jlong),
    },
    native_method! {
        static fn native_view_drawn(serial: jlong),
    },
];

fn run<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    activity: JObject<'local>,
    task: jlong,
) -> jni::errors::Result<()> {
    native_views::run(env, &activity, task)
}

fn native_view_drawn<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    serial: jlong,
) -> jni::errors::Result<()> {
    hear(Event::NativeViewDrawn(serial));
    Ok(())
}

fn edges_changed<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
) -> jni::errors::Result<()> {
    hear(Event::Edges([left, top, right, bottom]));
    Ok(())
}

fn edges_slide<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    ends: JIntArray<'local>,
    times: JLongArray<'local>,
    curve: JFloatArray<'local>,
) -> jni::errors::Result<()> {
    let (mut covered, mut told) = ([0; 3], [0; 3]);
    ends.get_region(env, 0, &mut covered)?;
    times.get_region(env, 0, &mut told)?;
    let mut steps = vec![0.0; curve.len(env)?];
    curve.get_region(env, 0, &mut steps)?;
    let ([from, to, least], [began, lasts, refresh]) = (covered, told);
    let nanos = |nanos: i64| Duration::from_nanos(nanos.max(0).unsigned_abs());
    hear(Event::Slides(Way {
        from,
        to: (to >= 0).then_some(to),
        least,
        began: (began != 0).then(|| instant(began)),
        lasts: nanos(lasts),
        refresh: nanos(refresh),
        curve: steps,
    }));
    Ok(())
}

fn show_frame<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    refresh: jlong,
) -> jni::errors::Result<()> {
    heard::show_frame((refresh != 0).then(|| instant(refresh)));
    Ok(())
}

fn edited<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    content: JString<'local>,
    anchor: jint,
    cursor: jint,
    from: jint,
    to: jint,
) -> jni::errors::Result<()> {
    hear(Event::Edited(Edit {
        text: content.try_to_string(env)?,
        selection: [anchor, cursor],
        composing: (from >= 0 && to >= 0).then_some([from, to]),
    }));
    Ok(())
}

fn submitted<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    hear(Event::Submitted);
    Ok(())
}

fn went_back<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    hear(Event::Back);
    Ok(())
}

fn back_started<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    hear(Event::BackStarted);
    Ok(())
}

fn back_moved<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    progress: jfloat,
) -> jni::errors::Result<()> {
    hear(Event::BackMoved(progress));
    Ok(())
}

fn back_cancelled<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<()> {
    hear(Event::BackCancelled);
    Ok(())
}

fn short_of_memory<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<()> {
    hear(Event::ShortOfMemory);
    Ok(())
}

fn menu_closed<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    hear(Event::MenuClosed);
    Ok(())
}

fn reading<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    on: jboolean,
) -> jni::errors::Result<()> {
    hear(Event::Reading(on));
    Ok(())
}

fn asked<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jint,
    action: jint,
    text: JString<'local>,
) -> jni::errors::Result<()> {
    hear(Event::Asked(number, action, text.try_to_string(env)?));
    Ok(())
}

fn marked<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jint,
    color: jint,
    width: jint,
) -> jni::errors::Result<()> {
    hear(Event::Marked(number, color, width));
    Ok(())
}

fn opened<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    link: JString<'local>,
) -> jni::errors::Result<()> {
    hear(Event::Opened(link.try_to_string(env)?));
    Ok(())
}

/// Gives the class of an activity's app its methods, ahead of anything it could say.
pub(crate) fn register(env: &mut Env, activity: &JObject) -> jni::errors::Result<()> {
    let loader = LoaderContext::FromObject(activity);
    let class = loader.load_class(env, jni_str!("dev.aratu.Native"), true)?;
    // SAFETY: `native_method!` builds each function from the signature it names, and the class
    // declares natives with those names and signatures.
    unsafe { env.register_native_methods(&class, &NATIVES) }
}

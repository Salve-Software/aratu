//! `MediaSession`, and the service that keeps an app that plays alive.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aratu_android::text_array;
use jni::objects::{JByteArray, JClass, JObject, JValue};
use jni::sys::{jint, jlong};
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use super::class::MediaClass;
use crate::controls::{Doing, MediaButton, Shown, TellPress};
use crate::labels::labels;

// In the order of their numbers in `Controls`.
const BUTTONS: [MediaButton; 7] = [
    MediaButton::Play,
    MediaButton::Pause,
    MediaButton::Next,
    MediaButton::Previous,
    MediaButton::Forward,
    MediaButton::Back,
    MediaButton::SeekTo(Duration::ZERO),
];
const NATIVES: [NativeMethod; 1] = [native_method! {
    static fn pressed(button: jint, millis: jlong),
}];

static CONTROLS: MediaClass = MediaClass::new(jni_str!("dev.aratu.media.Controls"), || &NATIVES);
static PRESSED: Mutex<Option<TellPress>> = Mutex::new(None);

thread_local! {
    static ARTWORK: RefCell<Option<Arc<[u8]>>> = const { RefCell::new(None) };
}

fn teller() -> MutexGuard<'static, Option<TellPress>> {
    PRESSED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn may_go_on_out_of_sight() -> bool {
    let are_declared = CONTROLS.with(|env, class, activity| {
        let signature = jni_sig!("(Landroid/content/Context;)Z");
        let activity = [JValue::Object(activity)];
        env.call_static_method(class, jni_str!("areDeclared"), signature, &activity)?
            .z()
    });
    are_declared.unwrap_or(false)
}

fn is_another_artwork(artwork: Option<&Arc<[u8]>>) -> bool {
    ARTWORK.with_borrow_mut(|before| {
        let is_same = match (before.as_ref(), artwork) {
            (Some(before), Some(now)) => Arc::ptr_eq(before, now),
            (before, now) => before.is_none() && now.is_none(),
        };
        *before = artwork.cloned();
        !is_same
    })
}

pub(crate) fn show(shown: &Shown, tell: TellPress) {
    *teller() = Some(tell);
    let artwork = shown.artwork.as_ref();
    let has_other_artwork = is_another_artwork(artwork);
    CONTROLS.with(|env, class, activity| {
        if has_other_artwork {
            let file = match artwork {
                Some(file) => env.byte_array_from_slice(file)?,
                None => JByteArray::null(),
            };
            let file = [JValue::Object(&file)];
            env.call_static_method(class, jni_str!("setArtwork"), jni_sig!("([B)V"), &file)?;
        }
        show_with(env, class, activity, shown)
    });
}

fn show_with(
    env: &mut Env,
    class: &JClass,
    activity: &JObject,
    shown: &Shown,
) -> errors::Result<()> {
    let what = &shown.what;
    let words = text_array(env, &[&what.title, &what.artist, &what.album])?;
    let labels = text_array(env, &labels())?;
    let doing = match shown.doing {
        Doing::Paused => 0,
        Doing::Playing => 1,
        Doing::Waiting => 2,
        Doing::Interrupted => 3,
    };
    let has = |(number, button): (usize, &MediaButton)| jint::from(shown.has(*button)) << number;
    let buttons = BUTTONS.iter().enumerate().map(has).sum();
    let duration = shown.duration.map_or(-1, |time| time.as_millis() as jlong);
    let arguments = [
        JValue::Object(activity),
        JValue::Object(&words),
        JValue::Object(&labels),
        JValue::Int(doing),
        JValue::Int(buttons),
        JValue::Long(shown.position.as_millis() as jlong),
        JValue::Long(duration),
        JValue::Float(shown.rate()),
    ];
    let signature =
        jni_sig!("(Landroid/content/Context;[Ljava/lang/String;[Ljava/lang/String;IIJJF)V");
    env.call_static_method(class, jni_str!("show"), signature, &arguments)
        .map(drop)
}

pub(crate) fn hide() {
    *teller() = None;
    CONTROLS.with(|env, class, activity| {
        let signature = jni_sig!("(Landroid/content/Context;)V");
        let activity = [JValue::Object(activity)];
        env.call_static_method(class, jni_str!("hide"), signature, &activity)
            .map(drop)
    });
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]
fn pressed<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    button: jint,
    millis: jlong,
) -> errors::Result<()> {
    let button = usize::try_from(button).ok();
    let button = button.and_then(|button| BUTTONS.get(button).copied());
    let tell = teller().clone();
    if let Some((button, tell)) = button.zip(tell) {
        tell(match button {
            MediaButton::SeekTo(_) => {
                let millis = u64::try_from(millis).unwrap_or_default();
                MediaButton::SeekTo(Duration::from_millis(millis))
            }
            button => button,
        });
    }
    Ok(())
}

//! The classes of `dev.aratu.media`, which have a thread of their own.

mod class;
pub(crate) mod controls;
mod failure;
pub(crate) mod session;

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aratu_android::with_activity;
use aratu_ui::NativeView;
use jni::objects::{JClass, JObject, JValue};
use jni::refs::Global;
use jni::sys::{jint, jlong};
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use class::MediaClass;

use crate::engine::SystemEngine;
use crate::event::{Event, Loaded, Tell, Told};
use crate::source::Place;
pub(crate) use crate::unsupported::sounds;

const NATIVES: [NativeMethod; 1] = [native_method! {
    static fn told(player: jlong, load: jint, event: jint, first: jlong, second: jlong),
}];

static SYSTEM_PLAYER: MediaClass =
    MediaClass::new(jni_str!("dev.aratu.media.SystemPlayer"), || &NATIVES);

static PLAYERS: Mutex<Vec<(jlong, Tell)>> = Mutex::new(Vec::new());
static LAST_NUMBER: AtomicI64 = AtomicI64::new(0);

fn players() -> MutexGuard<'static, Vec<(jlong, Tell)>> {
    PLAYERS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Engine {
    player: Option<Arc<Global<JObject<'static>>>>,
    number: jlong,
}

impl Engine {
    fn call<T>(&self, f: impl FnOnce(&mut Env, &JObject) -> errors::Result<T>) -> Option<T> {
        let player = self.player.as_ref()?;
        with_activity(|env, _| f(env, player.as_ref()))
    }
}

impl SystemEngine for Engine {
    fn new(tell: Tell) -> Self {
        let number = LAST_NUMBER.fetch_add(1, Ordering::Relaxed);
        players().push((number, tell));
        let player = SYSTEM_PLAYER.with(|env, class, activity| {
            let arguments = [JValue::Object(activity), JValue::Long(number)];
            let signature = jni_sig!("(Landroid/content/Context;J)V");
            let player = env.new_object(class, signature, &arguments)?;
            env.new_global_ref(player).map(Arc::new)
        });
        Self { player, number }
    }

    fn open(&self, load: u32, place: &Place) {
        let (address, is_file) = match place {
            Place::Address(address) => (address.to_string(), false),
            Place::File(path) => (path.to_string_lossy().into_owned(), true),
        };
        self.call(|env, player| {
            let address = env.new_string(address)?;
            let arguments = [
                JValue::Int(load as jint),
                JValue::Object(&address),
                JValue::Bool(is_file),
            ];
            let signature = jni_sig!("(ILjava/lang/String;Z)V");
            env.call_method(player, jni_str!("open"), signature, &arguments)
                .map(drop)
        });
    }

    fn film_view(&self) -> NativeView {
        let Some(player) = self.player.clone() else {
            return NativeView::default();
        };
        NativeView::new(move |env, activity| {
            let class = jni_str!("dev/aratu/media/FilmView");
            let arguments = [JValue::Object(activity), JValue::Object(&player)];
            let signature = jni_sig!("(Landroid/content/Context;Ldev/aratu/media/SystemPlayer;)V");
            env.new_object(class, signature, &arguments)
        })
    }

    fn set_viewed(&self, is_viewed: bool) {
        self.call(|env, player| {
            let is_viewed = [JValue::Bool(is_viewed)];
            env.call_method(player, jni_str!("setViewed"), jni_sig!("(Z)V"), &is_viewed)
                .map(drop)
        });
    }

    fn unload(&self) {
        self.call(|env, player| {
            env.call_method(player, jni_str!("unload"), jni_sig!("()V"), &[])
                .map(drop)
        });
    }

    fn play(&self, speed: f32) {
        self.call(|env, player| {
            let speed = [JValue::Float(speed)];
            env.call_method(player, jni_str!("play"), jni_sig!("(F)V"), &speed)
                .map(drop)
        });
    }

    fn pause(&self) {
        self.call(|env, player| {
            env.call_method(player, jni_str!("pause"), jni_sig!("()V"), &[])
                .map(drop)
        });
    }

    fn seek(&self, to: Duration) {
        self.call(|env, player| {
            let to = [JValue::Long(to.as_millis() as jlong)];
            env.call_method(player, jni_str!("seek"), jni_sig!("(J)V"), &to)
                .map(drop)
        });
    }

    fn set_volume(&self, volume: f32) {
        self.call(|env, player| {
            let volume = [JValue::Float(volume)];
            env.call_method(player, jni_str!("setVolume"), jni_sig!("(F)V"), &volume)
                .map(drop)
        });
    }

    fn set_looping(&self, is_looping: bool) {
        self.call(|env, player| {
            let is_looping = [JValue::Bool(is_looping)];
            env.call_method(
                player,
                jni_str!("setLooping"),
                jni_sig!("(Z)V"),
                &is_looping,
            )
            .map(drop)
        });
    }

    fn position(&self) -> Option<Duration> {
        let millis = self.call(|env, player| {
            env.call_method(player, jni_str!("position"), jni_sig!("()J"), &[])?
                .j()
        });
        let millis = u64::try_from(millis?).ok()?;
        Some(Duration::from_millis(millis))
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        players().retain(|(number, _)| *number != self.number);
        self.unload();
    }
}

fn film_size(packed: jlong) -> Option<[f32; 2]> {
    let [width, height] = [packed >> 32, packed & 0xffff_ffff].map(|side| side as f32);
    (width > 0.0 && height > 0.0).then_some([width, height])
}

// The numbers are those of `SystemPlayer`.
fn event_of(event: jint, first: jlong, second: jlong) -> Option<Event> {
    Some(match event {
        0 => Event::Ready(Loaded {
            duration: u64::try_from(first).ok().map(Duration::from_millis),
            film_size: film_size(second),
        }),
        1 => Event::FilmSize(film_size(second)?),
        2 => Event::FilmShown,
        3 => Event::Started,
        4 => Event::Waiting,
        5 => Event::Sought,
        6 => Event::Ended,
        7 => failure::event_of(first, second),
        _ => return None,
    })
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]
fn told<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    player: jlong,
    load: jint,
    event: jint,
    first: jlong,
    second: jlong,
) -> errors::Result<()> {
    let players = players();
    let player = players.iter().find(|(number, _)| *number == player);
    if let Some(((_, tell), event)) = player.zip(event_of(event, first, second)) {
        let load = load as u32;
        tell(Told { load, event });
    }
    Ok(())
}

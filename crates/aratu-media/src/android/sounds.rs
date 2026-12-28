//! `SoundPool`, which reads files alone.

use std::{io, thread};

use aratu_android::NativeClass;
use aratu_system::cache_directory;
use jni::objects::JValue;
use jni::{jni_sig, jni_str};

use crate::MediaSource;
use crate::source::write_once;

static SOUNDS: NativeClass = NativeClass::new(jni_str!("dev.aratu.media.Sounds"), || &[]);

// Nothing of the app waits for it, so a session does not tell of it.
pub(crate) fn load(number: u32, source: MediaSource) {
    let folder = cache_directory().join("media");
    let name = format!("{source:?}");
    let file = move || match source {
        MediaSource::File(path) => Ok(path),
        MediaSource::Static(bytes) => write_once(bytes, &folder),
        MediaSource::Bytes(bytes) => write_once(&bytes, &folder),
        MediaSource::Url(_) => Err(io::Error::other("it is at an address")),
    };
    let load = move || {
        let path = match file() {
            Ok(path) => path,
            Err(error) => return eprintln!("aratu: cannot write the sound {name}: {error}"),
        };
        SOUNDS.with(|env, class, _| {
            let path = env.new_string(path.to_string_lossy())?;
            let arguments = [JValue::Int(number as i32), JValue::Object(&path)];
            let signature = jni_sig!("(ILjava/lang/String;)V");
            env.call_static_method(class, jni_str!("load"), signature, &arguments)
                .map(drop)
        });
    };
    let named = thread::Builder::new().name("aratu-sound".into());
    if let Err(error) = named.spawn(load) {
        eprintln!("aratu: cannot load a sound: {error}");
    }
}

pub(crate) fn play(number: u32, volume: f32) {
    SOUNDS.with(|env, class, _| {
        let arguments = [JValue::Int(number as i32), JValue::Float(volume)];
        let signature = jni_sig!("(IF)V");
        env.call_static_method(class, jni_str!("play"), signature, &arguments)
            .map(drop)
    });
}

pub(crate) fn unload(number: u32) {
    SOUNDS.with(|env, class, _| {
        let number = [JValue::Int(number as i32)];
        env.call_static_method(class, jni_str!("unload"), jni_sig!("(I)V"), &number)
            .map(drop)
    });
}

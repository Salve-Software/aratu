//! Frames of the camera, searched for codes on the thread that takes them.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use aratu_android::NativeClass;
use aratu_codes::{Luma, read_luma};
use jni::objects::{JByteBuffer, JClass, JValue};
use jni::sys::{jint, jlong};
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use super::Preview;
use crate::codes::CodeWatch;

static FRAMES: NativeClass = NativeClass::new(jni_str!("dev.aratu.camera.CodeFrames"), || {
    const NATIVES: [NativeMethod; 1] = [native_method! {
        static fn read(
            watch: jlong,
            luma: java.nio.ByteBuffer,
            width: jint,
            height: jint,
            stride: jint,
        ),
    }];
    &NATIVES
});
static WATCHES: Mutex<Vec<(jlong, CodeWatch)>> = Mutex::new(Vec::new());

fn watches() -> MutexGuard<'static, Vec<(jlong, CodeWatch)>> {
    WATCHES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn number_of(watch: &CodeWatch) -> jlong {
    static LAST: AtomicI64 = AtomicI64::new(0);
    let mut watches = watches();
    watches.retain(|(_, watch)| watch.is_heard());
    if let Some((number, _)) = watches.iter().find(|(_, known)| known.is(watch)) {
        return *number;
    }
    let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    watches.push((number, watch.clone()));
    number
}

impl Preview {
    pub(crate) fn watch(&self, watch: &CodeWatch) {
        let number = number_of(watch);
        self.view.run(move |env, view| {
            FRAMES.with(|_, _, _| Ok(()));
            let arguments = [JValue::Long(number)];
            env.call_method(view, jni_str!("setWatch"), jni_sig!("(J)V"), &arguments)?;
            Ok(())
        });
    }
}

fn read<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jlong,
    luma: JByteBuffer<'local>,
    width: jint,
    height: jint,
    stride: jint,
) -> errors::Result<()> {
    let watch = watches()
        .iter()
        .find(|(it, _)| *it == number)
        .map(|(_, watch)| watch.clone());
    let Some(watch) = watch.filter(CodeWatch::is_heard) else {
        return Ok(());
    };
    let address = env.get_direct_buffer_address(&luma)?;
    let length = env.get_direct_buffer_capacity(&luma)?;
    // SAFETY: the frame is closed only after this function, and until then nothing writes to it.
    let pixels = unsafe { std::slice::from_raw_parts(address, length) };
    let [width, height, stride] = [width, height, stride].map(|side| side as usize);
    if let Some(luma) = Luma::new(pixels, [width, height], stride) {
        watch.see(read_luma(luma, &watch.kinds), Instant::now());
    }
    Ok(())
}

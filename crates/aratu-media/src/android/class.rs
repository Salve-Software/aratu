//! A class of `dev.aratu.media`, which is looked up once.

use std::sync::OnceLock;

use aratu_android::{load_class, with_activity};
use jni::objects::{JClass, JObject};
use jni::refs::Global;
use jni::strings::JNIStr;
use jni::{Env, NativeMethod, errors};

pub(super) struct MediaClass {
    name: &'static JNIStr,
    natives: fn() -> &'static [NativeMethod<'static>],
    loaded: OnceLock<Global<JClass<'static>>>,
}

impl MediaClass {
    pub(super) const fn new(
        name: &'static JNIStr,
        natives: fn() -> &'static [NativeMethod<'static>],
    ) -> Self {
        Self {
            name,
            natives,
            loaded: OnceLock::new(),
        }
    }

    pub(super) fn with<T>(
        &self,
        f: impl FnOnce(&mut Env, &JClass, &JObject) -> errors::Result<T>,
    ) -> Option<T> {
        with_activity(|env, activity| {
            let class = if let Some(class) = self.loaded.get() {
                class
            } else {
                let class = load_class(env, activity, self.name)?;
                // SAFETY: `native_method!` checks each signature, and the class declares these methods.
                unsafe { env.register_native_methods(&class, (self.natives)())? };
                let class = env.new_global_ref(class)?;
                self.loaded.get_or_init(|| class)
            };
            f(env, class.as_ref(), activity)
        })
    }
}

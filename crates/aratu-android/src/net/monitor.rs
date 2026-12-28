//! Whether there is a network, by `NetworkMonitor` in Java.

use std::sync::OnceLock;

use jni::objects::{JClass, JValue};
use jni::sys::jboolean;
use jni::{Env, NativeMethod, jni_sig, jni_str, native_method};

use crate::activity::NativeClass;

static MONITOR: NativeClass = NativeClass::new(jni_str!("dev.aratu.NetworkMonitor"), || {
    const NATIVES: [NativeMethod; 1] = [native_method! { static fn changed(is_online: jboolean) }];
    &NATIVES
});
static TELL: OnceLock<fn(bool)> = OnceLock::new();

/// Tells whether there is a network, soon and each time that it changes, on a thread of the system.
/// Nothing is told to an app that does not have the permission `ACCESS_NETWORK_STATE`.
pub fn watch(tell: fn(bool)) {
    TELL.get_or_init(|| tell);
    MONITOR.with_context(|env, class, context| {
        env.call_static_method(
            class,
            jni_str!("start"),
            jni_sig!("(Landroid/content/Context;)V"),
            &[JValue::Object(context)],
        )?;
        Ok(())
    });
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]
fn changed<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    is_online: jboolean,
) -> jni::errors::Result<()> {
    if let Some(tell) = TELL.get() {
        tell(is_online);
    }
    Ok(())
}

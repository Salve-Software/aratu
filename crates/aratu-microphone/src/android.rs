//! `dev.aratu.microphone.SystemRecorder`.

use std::path::Path;

use aratu_android::{
    PermissionState, permission_state, request_permissions, with_class, with_context,
};
use aratu_system::Permission;
use aratu_ui::ReplySender;
use jni::objects::{Global, JObject, JValue};
use jni::strings::JNIStr;
use jni::{jni_sig, jni_str};

const RECORDER: &JNIStr = jni_str!("dev.aratu.microphone.SystemRecorder");
const LOUDEST: f32 = 32_767.0;
static PERMISSIONS: [&str; 1] = ["android.permission.RECORD_AUDIO"];

pub(crate) struct Engine(Global<JObject<'static>>);

impl Engine {
    fn is_so(&self, method: &'static JNIStr) -> bool {
        let answer =
            with_context(|env, _| env.call_method(&self.0, method, jni_sig!("()Z"), &[])?.z());
        answer.unwrap_or(false)
    }
}

impl crate::worker::Engine for Engine {
    fn begin(file: &Path) -> Option<Self> {
        let recorder = with_class(RECORDER, |env, class, context| {
            let path = env.new_string(file.to_string_lossy())?;
            let signature = jni_sig!("(Landroid/content/Context;Ljava/lang/String;)V");
            let arguments = [JValue::Object(context), JValue::Object(&path)];
            let recorder = env.new_object(class, signature, &arguments)?;
            env.new_global_ref(recorder)
        });
        let mut engine = Self(recorder?);
        engine.go_on().then_some(engine)
    }

    fn go_on(&mut self) -> bool {
        self.is_so(jni_str!("goOn"))
    }

    fn pause(&mut self) {
        with_context(|env, _| {
            env.call_method(&self.0, jni_str!("pause"), jni_sig!("()V"), &[])?
                .v()
        });
    }

    fn is_going(&self) -> bool {
        self.is_so(jni_str!("isHeard"))
    }

    fn decibels(&mut self) -> f32 {
        let amplitude = with_context(|env, _| {
            env.call_method(&self.0, jni_str!("amplitude"), jni_sig!("()I"), &[])?
                .i()
        });
        20.0 * (amplitude.unwrap_or(0).max(1) as f32 / LOUDEST).log10()
    }

    fn end(self) -> bool {
        self.is_so(jni_str!("end"))
    }
}

pub(crate) fn permission() -> Permission {
    match permission_state(&PERMISSIONS) {
        PermissionState::Undecided => Permission::Undecided,
        PermissionState::Granted => Permission::Granted,
        PermissionState::Denied => Permission::Denied,
    }
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    request_permissions(&PERMISSIONS, || sender.send(()));
}

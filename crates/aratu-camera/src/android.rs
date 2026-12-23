//! The classes of `dev.aratu.camera`.

use std::path::PathBuf;

use aratu_android::{ViewHandle, callback, run_on_main_thread};
use aratu_ui::{NativeView, ReplySender, on_cleanup};
use jni::objects::{JObject, JString, JValue};
use jni::strings::JNIStr;
use jni::{Env, errors, jni_sig, jni_str};

use crate::{Facing, Preview as SharedPreview};

const CAMERA_VIEW: &JNIStr = jni_str!("dev/aratu/camera/CameraView");
const SYSTEM_CAMERA: &JNIStr = jni_str!("dev/aratu/camera/SystemCamera");

pub(crate) struct Preview {
    view: ViewHandle,
}

impl Preview {
    pub(crate) fn set_facing(&self, facing: Facing) {
        self.set(jni_str!("setFront"), facing == Facing::Front);
    }

    pub(crate) fn set_torch(&self, is_on: bool) {
        self.set(jni_str!("setTorch"), is_on);
    }

    fn set(&self, method: &'static JNIStr, value: bool) {
        self.view.run(move |env, view| {
            env.call_method(view, method, jni_sig!("(Z)V"), &[JValue::Bool(value)])?;
            Ok(())
        });
    }

    pub(crate) fn take_photo(&self, sender: ReplySender<Option<PathBuf>>) {
        self.view.run(move |env, view| {
            let on_taken = send_path(env, sender)?;
            let signature = jni_sig!("(Ljava/util/function/Consumer;)V");
            let arguments = [JValue::Object(&on_taken)];
            env.call_method(view, jni_str!("takePhoto"), signature, &arguments)?;
            Ok(())
        });
    }
}

pub(crate) fn native_view(
    preview: SharedPreview,
    (facing, is_torch_on): (Facing, bool),
) -> NativeView {
    let view = NativeView::new(move |env, activity| {
        let signature = jni_sig!("(Ldev/aratu/AratuActivity;Z)V");
        let arguments = [
            JValue::Object(activity),
            JValue::Bool(facing == Facing::Front),
        ];
        env.new_object(CAMERA_VIEW, signature, &arguments)
    });
    let shown = Preview {
        view: view.handle(),
    };
    shown.set_torch(is_torch_on);
    *preview.borrow_mut() = Some(shown);
    on_cleanup(move || *preview.borrow_mut() = None);
    view
}

pub(crate) fn request_permission(sender: ReplySender<bool>) {
    call_system_camera(jni_str!("requestPermission"), |env| {
        callback(env, |env, answer| {
            let value = env.call_method(answer, jni_str!("booleanValue"), jni_sig!("()Z"), &[])?;
            sender.send(value.z()?);
            Ok(())
        })
    });
}

pub(crate) fn open_camera(sender: ReplySender<Option<PathBuf>>) {
    call_system_camera(jni_str!("takePhoto"), |env| send_path(env, sender));
}

fn call_system_camera(
    method: &'static JNIStr,
    on_answer: impl for<'a> FnOnce(&mut Env<'a>) -> errors::Result<JObject<'a>> + Send + 'static,
) {
    run_on_main_thread(move |env, activity| {
        let on_answer = on_answer(env)?;
        let class = env.find_class(SYSTEM_CAMERA)?;
        let signature = jni_sig!("(Ldev/aratu/AratuActivity;Ljava/util/function/Consumer;)V");
        let arguments = [JValue::Object(activity), JValue::Object(&on_answer)];
        env.call_static_method(class, method, signature, &arguments)?;
        Ok(())
    });
}

fn send_path<'a>(
    env: &mut Env<'a>,
    sender: ReplySender<Option<PathBuf>>,
) -> errors::Result<JObject<'a>> {
    callback(env, |env, path| {
        let path = if path.is_null() {
            None
        } else {
            let path = env.new_local_ref(path)?;
            Some(env.cast_local::<JString>(path)?.try_to_string(env)?.into())
        };
        sender.send(path);
        Ok(())
    })
}

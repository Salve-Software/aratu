//! The classes of `dev.aratu.notifications`.

use std::time::Duration;

use aratu_android::{
    AndroidApp, PermissionState, permission_state, request_permissions, run_on_main_thread,
    with_activity,
};
use aratu_system::Permission;
use aratu_ui::ReplySender;
use jni::objects::{JObject, JValue};
use jni::strings::JNIStr;
use jni::{jni_sig, jni_str};

use crate::Notification;

const NOTIFICATIONS: &JNIStr = jni_str!("dev/aratu/notifications/Notifications");
const FIRST_WITH_PERMISSION: i32 = 33;
static PERMISSIONS: [&str; 1] = ["android.permission.POST_NOTIFICATIONS"];

pub(crate) fn prepare() {}

pub(crate) fn permission() -> Permission {
    if AndroidApp::sdk_version() < FIRST_WITH_PERMISSION {
        return if are_enabled() {
            Permission::Granted
        } else {
            Permission::Denied
        };
    }
    match permission_state(&PERMISSIONS) {
        PermissionState::Undecided => Permission::Undecided,
        PermissionState::Granted => Permission::Granted,
        PermissionState::Denied => Permission::Denied,
    }
}

fn are_enabled() -> bool {
    let are_enabled = with_activity(|env, activity| {
        let service = env.new_string("notification")?;
        let signature = jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;");
        let arguments = [JValue::Object(&service)];
        let manager = env.call_method(
            activity,
            jni_str!("getSystemService"),
            signature,
            &arguments,
        )?;
        let name = jni_str!("areNotificationsEnabled");
        env.call_method(manager.l()?, name, jni_sig!("()Z"), &[])?
            .z()
    });
    are_enabled.unwrap_or(false)
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    if AndroidApp::sdk_version() < FIRST_WITH_PERMISSION {
        return sender.send(());
    }
    request_permissions(&PERMISSIONS, || sender.send(()));
}

pub(crate) fn show(notification: Notification, delay: Duration) {
    run_on_main_thread(move |env, activity| {
        let id = env.new_string(&notification.id)?;
        let title = env.new_string(&notification.title)?;
        let body = env.new_string(&notification.body)?;
        let link = match &notification.link {
            Some(link) => env.new_string(link)?.into(),
            None => JObject::null(),
        };
        let class = env.find_class(NOTIFICATIONS)?;
        env.call_static_method(
            class,
            jni_str!("show"),
            jni_sig!(
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;J)V"
            ),
            &[
                JValue::Object(activity),
                JValue::Object(&id),
                JValue::Object(&title),
                JValue::Object(&body),
                JValue::Object(&link),
                JValue::Long(i64::try_from(delay.as_millis()).unwrap_or(i64::MAX)),
            ],
        )?;
        Ok(())
    });
}

pub(crate) fn cancel(id: &str) {
    let id = id.to_owned();
    run_on_main_thread(move |env, activity| {
        let id = env.new_string(id)?;
        let class = env.find_class(NOTIFICATIONS)?;
        let signature = jni_sig!("(Landroid/content/Context;Ljava/lang/String;)V");
        let arguments = [JValue::Object(activity), JValue::Object(&id)];
        env.call_static_method(class, jni_str!("cancel"), signature, &arguments)?;
        Ok(())
    });
}

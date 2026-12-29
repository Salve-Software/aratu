//! The classes of `dev.aratu.notifications`.

use aratu_android::{
    PermissionState, permission_state, request_permissions, run_on_main_thread, sdk_version,
    with_activity,
};
use aratu_system::Permission;
use aratu_ui::{ReplySender, Time};
use jni::objects::{JObject, JValue};
use jni::strings::JNIStr;
use jni::{Env, jni_sig, jni_str};

use crate::{Notification, When};

const NOTIFICATIONS: &JNIStr = jni_str!("dev/aratu/notifications/Notifications");
const SCHEDULE: &JNIStr = jni_str!("dev/aratu/notifications/Schedule");
const FIRST_WITH_PERMISSION: i32 = 33;
static PERMISSIONS: [&str; 1] = ["android.permission.POST_NOTIFICATIONS"];

pub(crate) fn prepare() {}

pub(crate) fn permission() -> Permission {
    if sdk_version() < FIRST_WITH_PERMISSION {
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
    if sdk_version() < FIRST_WITH_PERMISSION {
        return sender.send(());
    }
    request_permissions(&PERMISSIONS, || sender.send(()));
}

fn schedule<'a>(env: &mut Env<'a>, when: &When) -> jni::errors::Result<JObject<'a>> {
    let class = env.find_class(SCHEDULE)?;
    let minute_of = |time: Time| i32::from(time.hour()) * 60 + i32::from(time.minute());
    let made = match when {
        When::After(delay) => {
            let delay = i64::try_from(delay.as_millis()).unwrap_or(i64::MAX);
            let signature = jni_sig!("(J)Ldev/aratu/notifications/Schedule;");
            env.call_static_method(class, jni_str!("after"), signature, &[JValue::Long(delay)])
        }
        When::At(day, time) => {
            let day = JValue::Int(day.days_since_epoch());
            let signature = jni_sig!("(II)Ldev/aratu/notifications/Schedule;");
            let arguments = [day, JValue::Int(minute_of(*time))];
            env.call_static_method(class, jni_str!("on"), signature, &arguments)
        }
        When::Every(weekdays, time) => {
            let weekdays = weekdays.iter().fold(0, |all, day| all | 1 << day);
            let signature = jni_sig!("(II)Ldev/aratu/notifications/Schedule;");
            let arguments = [JValue::Int(weekdays), JValue::Int(minute_of(*time))];
            env.call_static_method(class, jni_str!("every"), signature, &arguments)
        }
    };
    made?.l()
}

pub(crate) fn show(notification: &Notification, when: &When) {
    let (notification, when) = (notification.clone(), when.clone());
    run_on_main_thread(move |env, activity| {
        let schedule = schedule(env, &when)?;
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
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ldev/aratu/notifications/Schedule;)V"
            ),
            &[
                JValue::Object(activity),
                JValue::Object(&id),
                JValue::Object(&title),
                JValue::Object(&body),
                JValue::Object(&link),
                JValue::Object(&schedule),
            ],
        )?;
        Ok(())
    });
}

// The dot on the icon is there by itself.
pub(crate) fn set_badge(_count: u32) {}

pub(crate) fn dismiss_all() {
    run_on_main_thread(|env, activity| {
        let class = env.find_class(NOTIFICATIONS)?;
        let signature = jni_sig!("(Landroid/content/Context;)V");
        let arguments = [JValue::Object(activity)];
        env.call_static_method(class, jni_str!("dismissAll"), signature, &arguments)?;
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

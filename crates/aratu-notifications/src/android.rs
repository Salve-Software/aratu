//! The classes of `dev.aratu.notifications`.

use aratu_android::{
    PermissionState, class_of_app, permission_state, request_permissions, run_on_main_thread,
    sdk_version, with_activity, with_context,
};
use aratu_system::Permission;
use aratu_ui::{ReplySender, Time};
use jni::errors::Result;
use jni::objects::{JObject, JValue};
use jni::strings::JNIStr;
use jni::{Env, jni_sig, jni_str};

use crate::{Notification, When};

const NOTIFICATIONS: &JNIStr = jni_str!("dev.aratu.notifications.Notifications");
const SCHEDULE: &JNIStr = jni_str!("dev.aratu.notifications.Schedule");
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
    let are_enabled = with_context(|env, context| {
        let service = env.new_string("notification")?;
        let signature = jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;");
        let arguments = [JValue::Object(&service)];
        let get_service = jni_str!("getSystemService");
        let manager = env.call_method(context, get_service, signature, &arguments)?;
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

// It takes some milliseconds, so the thread of an open app leaves it to the main one.
fn aside(f: impl FnOnce(&mut Env, &JObject) -> Result<()> + Send + 'static) {
    if with_activity(|_, _| Ok(())).is_some() {
        run_on_main_thread(f);
    } else {
        with_context(f);
    }
}

fn schedule<'a>(env: &mut Env<'a>, when: &When) -> Result<JObject<'a>> {
    let class = class_of_app(env, SCHEDULE)?;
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
    aside(move |env, context| {
        let schedule = schedule(env, &when)?;
        let id = env.new_string(&notification.id)?;
        let title = env.new_string(&notification.title)?;
        let body = env.new_string(&notification.body)?;
        let link = match &notification.link {
            Some(link) => env.new_string(link)?.into(),
            None => JObject::null(),
        };
        let class = class_of_app(env, NOTIFICATIONS)?;
        env.call_static_method(
            class,
            jni_str!("show"),
            jni_sig!(
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ldev/aratu/notifications/Schedule;)V"
            ),
            &[
                JValue::Object(context),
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
    aside(|env, context| {
        let class = class_of_app(env, NOTIFICATIONS)?;
        let signature = jni_sig!("(Landroid/content/Context;)V");
        let arguments = [JValue::Object(context)];
        env.call_static_method(class, jni_str!("dismissAll"), signature, &arguments)?;
        Ok(())
    });
}

pub(crate) fn cancel(id: &str) {
    let id = id.to_owned();
    aside(move |env, context| {
        let id = env.new_string(id)?;
        let class = class_of_app(env, NOTIFICATIONS)?;
        let signature = jni_sig!("(Landroid/content/Context;Ljava/lang/String;)V");
        let arguments = [JValue::Object(context), JValue::Object(&id)];
        env.call_static_method(class, jni_str!("cancel"), signature, &arguments)?;
        Ok(())
    });
}

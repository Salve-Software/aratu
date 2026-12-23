//! The classes of `dev.aratu.notifications`.

use std::time::Duration;

use aratu_android::{callback, run_on_main_thread};
use aratu_ui::ReplySender;
use jni::objects::{JObject, JValue};
use jni::strings::JNIStr;
use jni::{jni_sig, jni_str};

use crate::Notification;

const NOTIFICATIONS: &JNIStr = jni_str!("dev/aratu/notifications/Notifications");

pub(crate) fn prepare() {}

pub(crate) fn request_permission(sender: ReplySender<bool>) {
    run_on_main_thread(move |env, activity| {
        let on_answer = callback(env, |env, answer| {
            let is_allowed =
                env.call_method(answer, jni_str!("booleanValue"), jni_sig!("()Z"), &[])?;
            sender.send(is_allowed.z()?);
            Ok(())
        })?;
        let class = env.find_class(NOTIFICATIONS)?;
        let signature = jni_sig!("(Ldev/aratu/AratuActivity;Ljava/util/function/Consumer;)V");
        let arguments = [JValue::Object(activity), JValue::Object(&on_answer)];
        env.call_static_method(class, jni_str!("requestPermission"), signature, &arguments)?;
        Ok(())
    });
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

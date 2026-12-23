//! A tab of the browser, opened by `dev.aratu.auth.SignIn`.

use aratu_android::{callback, run_on_main_thread};
use aratu_ui::{ReplySender, reply};
use jni::objects::{JString, JValue};
use jni::{jni_sig, jni_str};

pub(crate) async fn sign_in(url: &str, scheme: &str) -> Option<String> {
    let (sender, link) = reply();
    start(url.to_owned(), scheme.to_owned(), sender);
    link.await.flatten()
}

fn start(url: String, scheme: String, sender: ReplySender<Option<String>>) {
    run_on_main_thread(move |env, activity| {
        let on_done = callback(env, |env, link| {
            let link = if link.is_null() {
                None
            } else {
                let link = env.new_local_ref(link)?;
                Some(env.cast_local::<JString>(link)?.try_to_string(env)?)
            };
            sender.send(link);
            Ok(())
        })?;
        let (url, scheme) = (env.new_string(url)?, env.new_string(scheme)?);
        let class = env.find_class(jni_str!("dev/aratu/auth/SignIn"))?;
        env.call_static_method(
            class,
            jni_str!("start"),
            jni_sig!(
                "(Ldev/aratu/AratuActivity;Ljava/lang/String;Ljava/lang/String;\
                 Ljava/util/function/Consumer;)V"
            ),
            &[
                JValue::Object(activity),
                JValue::Object(&url),
                JValue::Object(&scheme),
                JValue::Object(&on_done),
            ],
        )?;
        Ok(())
    });
}

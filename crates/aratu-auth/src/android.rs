//! A tab of the browser, opened by `dev.aratu.auth.SignIn`.

use aratu_android::{callback, kept_ask, run_on_main_thread, text_of};
use aratu_ui::{KeptAsk, ReplySender};
use jni::objects::JValue;
use jni::{jni_sig, jni_str};

pub(crate) struct OpenPage;

pub(crate) fn open(url: &str, scheme: &str, sender: ReplySender<Option<String>>) -> OpenPage {
    let (url, scheme) = (url.to_owned(), scheme.to_owned());
    let ask = KeptAsk::current();
    run_on_main_thread(move |env, activity| {
        let on_done = callback(env, |env, link| {
            sender.send(text_of(env, link)?);
            Ok(())
        })?;
        let (url, scheme) = (env.new_string(url)?, env.new_string(scheme)?);
        let ask = kept_ask(env, ask.as_ref().map(KeptAsk::parts))?;
        let class = env.find_class(jni_str!("dev/aratu/auth/SignIn"))?;
        env.call_static_method(
            class,
            jni_str!("start"),
            jni_sig!(
                "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;\
                 Ldev/aratu/KeptAsk;Ljava/util/function/Consumer;)V"
            ),
            &[
                JValue::Object(activity),
                JValue::Object(&url),
                JValue::Object(&scheme),
                JValue::Object(&ask),
                JValue::Object(&on_done),
            ],
        )?;
        Ok(())
    });
    OpenPage
}

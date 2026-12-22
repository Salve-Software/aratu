//! `android.webkit.WebView`, on a thread that is not the one of the app.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_android::ViewHandle;
use aratu_ui::{NativeView, ReplySender, Sender, on_cleanup};
use jni::objects::{JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use crate::{Desk, Error, News, Order, Source, outcome};

const NATIVES: [NativeMethod; 2] = [
    native_method! {
        static fn told(
            number: jlong,
            address: JString,
            title: JString,
            progress: jint,
            goes_back: jboolean,
            goes_forward: jboolean,
        ),
    },
    native_method! {
        static fn answered(number: jlong, question: jlong, answer: JString),
    },
];

/// Who hears of the page of a browser, and who waits for what its scripts give.
struct Hearing {
    number: jlong,
    news: Sender<News>,
    asked: Vec<(jlong, ReplySender<Result<String, Error>>)>,
}

static HEARING: Mutex<Vec<Hearing>> = Mutex::new(Vec::new());
static NEXT: AtomicI64 = AtomicI64::new(0);

fn hearing() -> MutexGuard<'static, Vec<Hearing>> {
    HEARING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn next() -> jlong {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn word(env: &mut Env, word: &JString) -> errors::Result<String> {
    match word.is_null() {
        true => Ok(String::new()),
        false => word.try_to_string(env),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Java hands over what it tells one by one"
)]
fn told<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jlong,
    address: JString<'local>,
    title: JString<'local>,
    progress: jint,
    goes_back: jboolean,
    goes_forward: jboolean,
) -> errors::Result<()> {
    let news = News {
        address: word(env, &address)?,
        title: word(env, &title)?,
        progress: progress as f32 / 100.0,
        loads: progress < 100,
        goes_back,
        goes_forward,
    };
    if let Some(page) = hearing().iter().find(|page| page.number == number) {
        page.news.send(news);
    }
    Ok(())
}

fn answered<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jlong,
    question: jlong,
    answer: JString<'local>,
) -> errors::Result<()> {
    let answer = word(env, &answer)?;
    let mut hearing = hearing();
    let page = hearing.iter_mut().find(|page| page.number == number);
    let asked = page.and_then(|page| {
        let at = page
            .asked
            .iter()
            .position(|(asked, _)| *asked == question)?;
        Some(page.asked.swap_remove(at).1)
    });
    drop(hearing);
    if let Some(replier) = asked {
        replier.send(outcome(answer));
    }
    Ok(())
}

/// A browser on the thread of the views, made or yet to be, and the number it tells of itself by.
pub(crate) struct Browser {
    view: ViewHandle,
    number: jlong,
}

impl Browser {
    pub(crate) fn obey(&self, order: Order) {
        let (method, word) = match order {
            Order::Go(Source::Address(address)) => (jni_str!("load"), Some(address)),
            Order::Go(Source::Html(html)) => (jni_str!("show"), Some(html)),
            Order::Back => (jni_str!("back"), None),
            Order::Forward => (jni_str!("forward"), None),
            Order::Reload => (jni_str!("reload"), None),
            Order::Stop => (jni_str!("stop"), None),
            Order::Run(script, replier) => return self.ask(script, replier),
        };
        self.view.run(move |env, view| {
            match word {
                Some(word) => {
                    let word = env.new_string(word)?;
                    let word = [JValue::Object(&word)];
                    env.call_method(view, method, jni_sig!("(Ljava/lang/String;)V"), &word)?;
                }
                None => {
                    env.call_method(view, method, jni_sig!("()V"), &[])?;
                }
            }
            Ok(())
        });
    }

    fn ask(&self, script: String, replier: ReplySender<Result<String, Error>>) {
        let question = next();
        let mut hearing = hearing();
        if let Some(page) = hearing.iter_mut().find(|page| page.number == self.number) {
            page.asked.push((question, replier));
        }
        drop(hearing);
        self.view.run(move |env, view| {
            let script = env.new_string(script)?;
            let asked = [JValue::Object(&script), JValue::Long(question)];
            let kind = jni_sig!("(Ljava/lang/String;J)V");
            env.call_method(view, jni_str!("run"), kind, &asked)?;
            Ok(())
        });
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        hearing().retain(|page| page.number != self.number);
        self.obey(Order::Stop);
    }
}

fn make<'a>(
    env: &mut Env<'a>,
    activity: &JObject<'a>,
    number: jlong,
) -> errors::Result<JObject<'a>> {
    let class = env.find_class(jni_str!("dev/aratu/web/Browser"))?;
    // SAFETY: `native_method!` builds each function from the signature it names, and the class
    // declares natives with those names and signatures.
    unsafe { env.register_native_methods(&class, &NATIVES)? };
    let made_with = [JValue::Object(activity), JValue::Long(number)];
    env.new_object(class, jni_sig!("(Landroid/content/Context;J)V"), &made_with)
}

/// A browser that takes the orders of a desk from now on, and has them once it is on the screen.
pub(crate) fn view(desk: Rc<RefCell<Desk>>, news: Sender<News>) -> NativeView {
    let number = next();
    let view = NativeView::new(move |env, activity| make(env, activity, number));
    hearing().push(Hearing {
        number,
        news,
        asked: Vec::new(),
    });
    desk.borrow_mut().open(Browser {
        view: view.handle(),
        number,
    });
    on_cleanup(move || desk.borrow_mut().close());
    view
}

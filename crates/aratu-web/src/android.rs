//! `android.webkit.WebView`, which lives on the main thread, away from the thread of the app.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use aratu_android::{ViewHandle, run_on_main_thread, text_array};
use aratu_ui::net::{Method, Request};
use aratu_ui::{NativeView, ReplySender, Sender, on_cleanup};
use jni::objects::{JClass, JFloatArray, JObject, JString, JValue};
use jni::strings::JNIStr;
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use crate::address::Place;
use crate::controller::{Command, Controller, Execute, Listener};
use crate::event::{PageEvent, PageState, Scrolled};
use crate::rules::Rules;
use crate::script::{parse_result, wrap_script};
use crate::source::Source;
use crate::view::View;
use crate::{Error, LoadError};

type ScriptReply = ReplySender<Result<String, Error>>;

const NATIVES: [NativeMethod; 9] = [
    native_method! {
        static fn state_changed(
            id: jlong,
            url: JString,
            title: JString,
            progress: jint,
            can_go_back: jboolean,
            can_go_forward: jboolean,
        ),
    },
    native_method! {
        static fn page_arrived(id: jlong, http_error: jint),
    },
    native_method! {
        static fn page_finished(id: jlong),
    },
    native_method! {
        static fn page_ended(id: jlong),
    },
    native_method! {
        static fn load_failed(id: jlong, url: JString, message: JString, code: jint),
    },
    native_method! {
        static fn page_scrolled(id: jlong, sides: jfloat[]),
    },
    native_method! {
        static fn is_caught(id: jlong, url: JString) -> jboolean,
    },
    native_method! {
        static fn said(id: jlong, listener: jint, text: JString),
    },
    native_method! {
        static fn script_finished(id: jlong, script_id: jlong, result: JString),
    },
];

// Java knows the store of a private page by this number, and empties it once the page has ended.
pub(crate) struct Store(jlong);

impl Default for Store {
    fn default() -> Self {
        Self(next_id())
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let page = self.0;
        run_on_main_thread(move |env, _activity| {
            let class = env.find_class(jni_str!("dev/aratu/web/PrivateStore"))?;
            let page = [JValue::Long(page)];
            env.call_static_method(class, jni_str!("end"), jni_sig!("(J)V"), &page)?;
            Ok(())
        });
    }
}

struct Client {
    id: jlong,
    events: Sender<PageEvent>,
    rules: Rules,
    scripts: Vec<(jlong, ScriptReply)>,
}

static CLIENTS: Mutex<Vec<Client>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicI64 = AtomicI64::new(0);

pub(crate) fn native_view(
    controller: Rc<RefCell<Controller>>,
    events: Sender<PageEvent>,
) -> NativeView {
    let id = next_id();
    let (rules, store) = {
        let controller = controller.borrow();
        let store = controller.store.as_ref().map(|store| store.0);
        (controller.rules.clone(), store)
    };
    let view = NativeView::new(move |env, activity| create_view(env, activity, id, store));
    clients().push(Client {
        id,
        events,
        rules,
        scripts: Vec::new(),
    });
    controller.borrow_mut().attach(View::OfSystem(WebView {
        view: view.handle(),
        id,
    }));
    on_cleanup(move || controller.borrow_mut().detach());
    view
}

fn create_view<'a>(
    env: &mut Env<'a>,
    activity: &JObject<'a>,
    id: jlong,
    store: Option<jlong>,
) -> errors::Result<JObject<'a>> {
    let native = env.find_class(jni_str!("dev/aratu/web/Native"))?;
    // SAFETY: `native_method!` checks each signature, and the class declares these methods.
    unsafe { env.register_native_methods(&native, &NATIVES)? };
    let class = env.find_class(jni_str!("dev/aratu/web/PageView"))?;
    let arguments = [
        JValue::Object(activity),
        JValue::Long(id),
        JValue::Bool(store.is_some()),
        JValue::Long(store.unwrap_or_default()),
    ];
    let signature = jni_sig!("(Landroid/content/Context;JZJ)V");
    env.new_object(class, signature, &arguments)
}

fn clients() -> MutexGuard<'static, Vec<Client>> {
    CLIENTS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn next_id() -> jlong {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

pub(crate) struct WebView {
    view: ViewHandle,
    id: jlong,
}

impl WebView {
    fn call(&self, method: &'static JNIStr) {
        self.view.run(move |env, view| {
            env.call_method(view, method, jni_sig!("()V"), &[])?;
            Ok(())
        });
    }

    fn load(&self, request: Request) {
        self.view.run(move |env, view| {
            let url = env.new_string(&request.url)?;
            if request.method == Method::Post {
                let form = env.byte_array_from_slice(&request.body)?;
                let arguments = [JValue::Object(&url), JValue::Object(&form)];
                let signature = jni_sig!("(Ljava/lang/String;[B)V");
                env.call_method(view, jni_str!("loadForm"), signature, &arguments)?;
                return Ok(());
            }
            let headers = request.headers.into_iter();
            let headers: Vec<String> = headers.flat_map(|(name, value)| [name, value]).collect();
            let headers = text_array(env, &headers)?;
            let arguments = [JValue::Object(&url), JValue::Object(&headers)];
            let signature = jni_sig!("(Ljava/lang/String;[Ljava/lang/String;)V");
            env.call_method(view, jni_str!("load"), signature, &arguments)?;
            Ok(())
        });
    }

    fn load_html(&self, html: Arc<str>, address: Option<String>) {
        self.view.run(move |env, view| {
            let html = env.new_string(html)?;
            let address = match address {
                Some(address) => env.new_string(address)?.into(),
                None => JObject::null(),
            };
            let arguments = [JValue::Object(&html), JValue::Object(&address)];
            let signature = jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V");
            env.call_method(view, jni_str!("loadHtml"), signature, &arguments)?;
            Ok(())
        });
    }

    fn hear(&self, listener: &Listener) {
        let sites: Vec<String> = listener.sites.iter().map(Place::site).collect();
        let (name, number) = (listener.name.clone(), listener.number as jint);
        self.view.run(move |env, view| {
            let name = env.new_string(name)?;
            let sites = text_array(env, &sites)?;
            let arguments = [
                JValue::Object(&name),
                JValue::Object(&sites),
                JValue::Int(number),
            ];
            let signature = jni_sig!("(Ljava/lang/String;[Ljava/lang/String;I)V");
            env.call_method(view, jni_str!("listen"), signature, &arguments)?;
            Ok(())
        });
    }

    fn evaluate(&self, script: &str, reply: ScriptReply) {
        let script = wrap_script(script);
        let script_id = next_id();
        if let Some(client) = clients().iter_mut().find(|client| client.id == self.id) {
            client.scripts.push((script_id, reply));
        }
        self.view.run(move |env, view| {
            let script = env.new_string(script)?;
            let arguments = [JValue::Object(&script), JValue::Long(script_id)];
            let signature = jni_sig!("(Ljava/lang/String;J)V");
            env.call_method(view, jni_str!("evaluate"), signature, &arguments)?;
            Ok(())
        });
    }
}

impl Execute for WebView {
    fn execute(&self, command: Command) {
        match command {
            Command::Load(Source::Request(request)) => self.load(request),
            Command::Load(Source::Html { html, address }) => self.load_html(html, address),
            Command::Back => self.call(jni_str!("goBack")),
            Command::Forward => self.call(jni_str!("goForward")),
            Command::Reload => self.call(jni_str!("reload")),
            Command::Stop => self.call(jni_str!("stop")),
            Command::FollowScroll => self.call(jni_str!("followScroll")),
            Command::Listen(listener) => self.hear(&listener),
            Command::Evaluate(script, reply) => self.evaluate(&script, reply),
        }
    }
}

impl Drop for WebView {
    fn drop(&mut self) {
        clients().retain(|client| client.id != self.id);
        self.execute(Command::Stop);
    }
}

fn to_string(env: &mut Env, text: &JString) -> errors::Result<String> {
    if text.is_null() {
        return Ok(String::new());
    }
    text.try_to_string(env)
}

#[expect(clippy::too_many_arguments, reason = "JNI adds two of its own")]
fn state_changed<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    url: JString<'local>,
    title: JString<'local>,
    progress: jint,
    can_go_back: jboolean,
    can_go_forward: jboolean,
) -> errors::Result<()> {
    let state = PageState {
        url: to_string(env, &url)?,
        title: to_string(env, &title)?,
        progress: progress as f32 / 100.0,
        is_loading: progress < 100,
        can_go_back,
        can_go_forward,
    };
    send(id, PageEvent::Changed(state));
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]
fn page_arrived<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    http_error: jint,
) -> errors::Result<()> {
    let http_error = u16::try_from(http_error).ok().filter(|error| *error > 0);
    send(id, PageEvent::Arrived { http_error });
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]
fn page_finished<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
) -> errors::Result<()> {
    send(id, PageEvent::Finished);
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "`native_method!` only takes functions that return a `Result`"
)]
fn page_ended<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
) -> errors::Result<()> {
    if let Some(client) = clients().iter_mut().find(|client| client.id == id) {
        client.scripts.clear();
        client.events.send(PageEvent::ProcessEnded);
    }
    Ok(())
}

fn load_failed<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    url: JString<'local>,
    message: JString<'local>,
    code: jint,
) -> errors::Result<()> {
    let error = LoadError {
        url: to_string(env, &url)?,
        message: to_string(env, &message)?,
        code,
    };
    send(id, PageEvent::Failed(error));
    Ok(())
}

fn page_scrolled<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    sides: JFloatArray<'local>,
) -> errors::Result<()> {
    let mut read = [0.0; 6];
    sides.get_region(env, 0, &mut read)?;
    let [across, down, width, height, shown_width, shown_height] = read;
    let scrolled = Scrolled {
        offset: [across, down],
        content: [width, height],
        shown: [shown_width, shown_height],
    };
    send(id, PageEvent::Scrolled(scrolled));
    Ok(())
}

fn is_caught<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    url: JString<'local>,
) -> errors::Result<jboolean> {
    let url = to_string(env, &url)?;
    let asked = clients()
        .iter()
        .find(|client| client.id == id)
        .map(|client| (client.rules.clone(), client.events.clone()));
    Ok(asked.is_some_and(|(rules, events)| rules.catch_and_tell(&url, &events)))
}

fn said<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    listener: jint,
    text: JString<'local>,
) -> errors::Result<()> {
    let text = to_string(env, &text)?;
    let listener = usize::try_from(listener).unwrap_or(usize::MAX);
    send(id, PageEvent::Said { listener, text });
    Ok(())
}

fn send(id: jlong, event: PageEvent) {
    if let Some(client) = clients().iter().find(|client| client.id == id) {
        client.events.send(event);
    }
}

fn script_finished<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    id: jlong,
    script_id: jlong,
    result: JString<'local>,
) -> errors::Result<()> {
    let result = to_string(env, &result)?;
    if let Some(reply) = take_script(id, script_id) {
        reply.send(parse_result(result));
    }
    Ok(())
}

fn take_script(id: jlong, script_id: jlong) -> Option<ScriptReply> {
    let mut clients = clients();
    let scripts = &mut clients.iter_mut().find(|client| client.id == id)?.scripts;
    let index = scripts.iter().position(|(id, _)| *id == script_id)?;
    Some(scripts.swap_remove(index).1)
}

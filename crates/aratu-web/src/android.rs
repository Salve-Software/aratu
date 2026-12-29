//! `android.webkit.WebView`, which lives on the main thread, away from the thread of the app.

use std::cell::RefCell;
use std::iter;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_android::{ViewHandle, run_on_main_thread, text_array};
use aratu_ui::net::{Method, Request};
use aratu_ui::{NativeView, ReplySender, Sender, on_cleanup};
use jni::objects::{JClass, JFloatArray, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, NativeMethod, errors, jni_sig, jni_str, native_method};

use crate::address::Place;
use crate::controller::{Command, Controller, Execute, Listener};
use crate::event::{PageEvent, PageState, Scrolled};
use crate::rules::Rules;
use crate::script::{parse_result, script_to, wrap_script};
use crate::source::Source;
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
    controller.borrow_mut().attach(WebView {
        view: view.handle(),
        id,
    });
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
    fn tell(&self, command: &'static str, texts: Vec<String>, number: jlong) {
        self.view.run(move |env, view| {
            let command = env.new_string(command)?;
            let texts = text_array(env, &texts)?;
            let arguments = [
                JValue::Object(&command),
                JValue::Object(&texts),
                JValue::Long(number),
            ];
            let signature = jni_sig!("(Ljava/lang/String;[Ljava/lang/String;J)V");
            env.call_method(view, jni_str!("execute"), signature, &arguments)?;
            Ok(())
        });
    }

    fn load(&self, request: Request) {
        if request.method == Method::Post {
            let form = String::from_utf8_lossy(&request.body).into_owned();
            return self.tell("loadForm", vec![request.url, form], 0);
        }
        let headers = request.headers.into_iter();
        let headers = headers.flat_map(|(name, value)| [name, value]);
        self.tell("load", iter::once(request.url).chain(headers).collect(), 0);
    }

    fn evaluate(&self, script: &str, reply: ScriptReply) {
        let script_id = next_id();
        if let Some(client) = clients().iter_mut().find(|client| client.id == self.id) {
            client.scripts.push((script_id, reply));
        }
        self.tell("evaluate", vec![wrap_script(script)], script_id);
    }

    fn hear(&self, listener: &Listener) {
        let sites = listener.sites.iter().map(Place::site);
        let texts = iter::once(listener.name.clone()).chain(sites).collect();
        self.tell("listen", texts, listener.number as jlong);
    }
}

impl Execute for WebView {
    fn execute(&self, command: Command) {
        match command {
            Command::Load(Source::Request(request)) => self.load(request),
            Command::Load(Source::Html { html, address }) => {
                let texts = iter::once(html.to_string()).chain(address).collect();
                self.tell("loadHtml", texts, 0);
            }
            Command::GoTo(address) => {
                self.tell("evaluate", vec![script_to(&address)], next_id());
            }
            Command::Back => self.tell("goBack", Vec::new(), 0),
            Command::Forward => self.tell("goForward", Vec::new(), 0),
            Command::Reload => self.tell("reload", Vec::new(), 0),
            Command::Stop => self.tell("stop", Vec::new(), 0),
            Command::FollowScroll => self.tell("followScroll", Vec::new(), 0),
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

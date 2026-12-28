//! Web pages as elements, shown by the web view of the system.
#![cfg_attr(
    any(target_vendor = "apple", target_os = "android"),
    expect(
        unsafe_code,
        reason = "the web views of the system are Objective-C and Java"
    )
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod unsupported;

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_ui::{
    Element, ReplySender, Signal, ask_outside, listen_outside, native, now, signal, untrack,
};
use serde::{Deserialize, Serialize};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use unsupported as platform;

const RESTORE_PAUSE: Duration = Duration::from_secs(10);

/// Why a script returned no result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum Error {
    #[error("the page is not on the screen")]
    NotShown,
    #[error("the script failed: {0}")]
    Script(String),
}

/// Why a page did not load, as the system says it. Each system has numbers of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{url} did not load: {message}")]
pub struct LoadError {
    pub url: String,
    pub message: String,
    pub code: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    Url(String),
    Html(String),
}

#[derive(Debug)]
#[cfg_attr(
    not(any(target_vendor = "apple", target_os = "android", test)),
    expect(dead_code, reason = "no page is shown there")
)]
enum Command {
    Load(Source),
    Back,
    Forward,
    Reload,
    Stop,
    FollowScroll,
    Evaluate(String, ReplySender<Result<String, Error>>),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct PageState {
    url: String,
    title: String,
    progress: f32,
    is_loading: bool,
    can_go_back: bool,
    can_go_forward: bool,
}

#[derive(Debug, Serialize, Deserialize)]
enum PageEvent {
    Changed(PageState),
    Failed(LoadError),
    Scrolled([f32; 2]),
    ProcessEnded,
}

trait Execute {
    fn execute(&self, command: Command);
}

// A page has a web view only while it is on the screen. Commands wait for one, and a new one loads
// what the last one showed.
struct Controller<V = platform::WebView> {
    web_view: Option<V>,
    queue: Vec<Command>,
    source: Option<Source>,
    restored_at: Option<Instant>,
    is_lost: bool,
    follows_scroll: bool,
}

impl<V> Default for Controller<V> {
    fn default() -> Self {
        Self {
            web_view: None,
            queue: Vec::new(),
            source: None,
            restored_at: None,
            is_lost: false,
            follows_scroll: false,
        }
    }
}

impl<V: Execute> Controller<V> {
    fn execute(&mut self, command: Command) {
        let is_retry = self.is_lost && matches!(command, Command::Reload);
        let command = match self.source.clone().filter(|_| is_retry) {
            Some(source) => Command::Load(source),
            None => command,
        };
        if let Command::Load(source) = &command {
            self.source = Some(source.clone());
            self.is_lost = false;
        }
        match &self.web_view {
            Some(web_view) => web_view.execute(command),
            None => self.queue.push(command),
        }
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "this platform has no web view")
    )]
    fn attach(&mut self, web_view: V) {
        if self.follows_scroll {
            web_view.execute(Command::FollowScroll);
        }
        let has_load = self
            .queue
            .iter()
            .any(|command| matches!(command, Command::Load(_)));
        if !has_load && let Some(source) = self.source.clone() {
            web_view.execute(Command::Load(source));
        }
        for command in self.queue.drain(..) {
            web_view.execute(command);
        }
        self.web_view = Some(web_view);
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "this platform has no web view")
    )]
    fn detach(&mut self) {
        self.web_view = None;
    }

    // A page that keeps ending is left empty until it is told to reload.
    fn restore(&mut self, now: Instant) {
        let last = self.restored_at.replace(now);
        self.is_lost = true;
        if last.is_none_or(|last| now.saturating_duration_since(last) > RESTORE_PAUSE) {
            self.execute(Command::Reload);
        }
    }

    fn follow_scroll(&mut self) {
        let was_followed = std::mem::replace(&mut self.follows_scroll, true);
        if let Some(web_view) = self.web_view.as_ref().filter(|_| !was_followed) {
            web_view.execute(Command::FollowScroll);
        }
    }

    fn follow(&mut self, url: &str) {
        if url.contains("://") {
            self.source = Some(Source::Url(url.to_owned()));
        }
    }
}

/// A web page, which lives as long as the scope that made it. Its getters are reactive. A link to a file
/// that it cannot show, or to another app, opens there.
#[derive(Clone, Copy)]
pub struct Page {
    url: Signal<String>,
    title: Signal<String>,
    progress: Signal<f32>,
    is_loading: Signal<bool>,
    can_go_back: Signal<bool>,
    can_go_forward: Signal<bool>,
    scroll_offset: Signal<[f32; 2]>,
    load_error: Signal<Option<LoadError>>,
    controller: Signal<Rc<RefCell<Controller>>>,
}

impl Default for Page {
    fn default() -> Self {
        Self::new()
    }
}

impl Page {
    /// Creates an empty page.
    pub fn new() -> Self {
        Self {
            url: signal(String::new()),
            title: signal(String::new()),
            progress: signal(0.0),
            is_loading: signal(false),
            can_go_back: signal(false),
            can_go_forward: signal(false),
            scroll_offset: signal([0.0; 2]),
            load_error: signal(None),
            controller: signal(Rc::default()),
        }
    }

    /// Creates a page and loads a URL. iOS and Android only allow `https` by default.
    pub fn from_url(url: impl Into<String>) -> Self {
        let page = Self::new();
        page.load(url);
        page
    }

    /// Returns the element that shows the page. Set its size, and mount only one at a time.
    pub fn element(self) -> Element {
        let events = listen_outside("web page", move |event| match event {
            PageEvent::Changed(state) => self.update(state),
            PageEvent::Failed(error) => self.load_error.set(Some(error)),
            PageEvent::Scrolled(offset) => self.scroll_offset.set(offset),
            PageEvent::ProcessEnded => self.controller().borrow_mut().restore(now()),
        });
        let view = events.map(|events| platform::native_view(self.controller(), events));
        native(view.unwrap_or_default())
    }

    pub fn load(self, url: impl Into<String>) {
        let url = url.into();
        self.url.set(url.clone());
        self.execute(Command::Load(Source::Url(url)));
    }

    pub fn load_html(self, html: impl Into<String>) {
        self.execute(Command::Load(Source::Html(html.into())));
    }

    pub fn go_back(self) {
        self.execute(Command::Back);
    }

    pub fn go_forward(self) {
        self.execute(Command::Forward);
    }

    pub fn reload(self) {
        self.execute(Command::Reload);
    }

    pub fn stop(self) {
        self.execute(Command::Stop);
    }

    /// Runs JavaScript in the page and returns the value of its last expression as JSON. It waits
    /// until the page is on the screen.
    pub fn evaluate(self, script: impl AsRef<str>) -> impl Future<Output = Result<String, Error>> {
        let script = wrap_script(script.as_ref());
        let result = ask_outside("script of a web page", |sender| {
            self.execute(Command::Evaluate(script, sender));
        });
        async move { result.await.unwrap_or(Err(Error::NotShown)) }
    }

    pub fn url(self) -> String {
        self.url.get()
    }

    pub fn title(self) -> String {
        self.title.get()
    }

    /// Returns the loaded part of the page, from 0 to 1.
    pub fn progress(self) -> f32 {
        self.progress.get()
    }

    pub fn is_loading(self) -> bool {
        self.is_loading.get()
    }

    pub fn can_go_back(self) -> bool {
        self.can_go_back.get()
    }

    pub fn can_go_forward(self) -> bool {
        self.can_go_forward.get()
    }

    /// Returns how far the page is scrolled, across and down. It is followed from the first call on.
    pub fn scroll_offset(self) -> [f32; 2] {
        self.controller().borrow_mut().follow_scroll();
        self.scroll_offset.get()
    }

    /// Returns why the page did not load, until it starts to load again or another one does.
    pub fn load_error(self) -> Option<LoadError> {
        self.load_error.get()
    }

    fn controller(self) -> Rc<RefCell<Controller>> {
        untrack(|| self.controller.get())
    }

    fn execute(self, command: Command) {
        self.controller().borrow_mut().execute(command);
    }

    fn update(self, state: PageState) {
        self.controller().borrow_mut().follow(&state.url);
        if state.is_loading && !self.is_loading.get_untracked() {
            self.load_error.set(None);
        }
        self.url.set(state.url);
        self.title.set(state.title);
        self.progress.set(state.progress);
        self.is_loading.set(state.is_loading);
        self.can_go_back.set(state.can_go_back);
        self.can_go_forward.set(state.can_go_forward);
    }
}

// Android does not report the errors of a script, so the script returns its own: this prefix and
// the code points of the message, which need no escaping.
const ERROR_PREFIX: &str = "{\"aratu: the script failed\":[";

fn wrap_script(script: &str) -> String {
    let code_points = "Array.from(String(error), letter => letter.codePointAt(0))";
    format!("try {{\n{script}\n}} catch (error) {{ ({ERROR_PREFIX}...{code_points}]}}) }}")
}

#[cfg_attr(
    not(any(target_vendor = "apple", target_os = "android", test)),
    expect(dead_code, reason = "this platform has no web view")
)]
fn parse_result(json: String) -> Result<String, Error> {
    let error = json.strip_prefix(ERROR_PREFIX);
    let Some(code_points) = error.and_then(|rest| rest.strip_suffix("]}")) else {
        return Ok(json);
    };
    let message = code_points
        .split(',')
        .filter_map(|code_point| char::from_u32(code_point.parse().ok()?))
        .collect();
    Err(Error::Script(message))
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column, spawn};

    use super::*;

    #[derive(Clone, Default)]
    struct Recorded(Rc<RefCell<Vec<String>>>);

    impl Execute for Recorded {
        fn execute(&self, command: Command) {
            let told = match command {
                Command::Load(Source::Url(url)) => url,
                Command::Load(Source::Html(html)) => html,
                other => format!("{other:?}"),
            };
            self.0.borrow_mut().push(told);
        }
    }

    impl Recorded {
        fn shown_by(controller: &mut Controller<Self>) -> Vec<String> {
            let view = Self::default();
            controller.attach(view.clone());
            view.0.take()
        }
    }

    fn url(url: &str) -> Command {
        Command::Load(Source::Url(url.into()))
    }

    #[test]
    fn what_a_page_is_told_before_it_is_shown_happens_in_order() {
        let mut controller = Controller::default();
        for command in [url("https://a.example"), Command::Reload, Command::Back] {
            controller.execute(command);
        }
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["https://a.example", "Reload", "Back"]);
        assert!(controller.queue.is_empty());
    }

    #[test]
    fn a_page_that_is_shown_again_is_where_it_was() {
        let mut controller = Controller::default();
        controller.execute(url("https://a.example"));
        Recorded::shown_by(&mut controller);
        controller.follow("https://a.example/news");
        controller.detach();
        assert_eq!(
            Recorded::shown_by(&mut controller),
            ["https://a.example/news"]
        );

        controller.detach();
        controller.execute(url("https://b.example"));
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(
            told,
            ["https://b.example"],
            "and not the last one before it"
        );
    }

    #[test]
    fn a_page_made_of_text_is_not_lost_for_its_address_without_a_place() {
        let mut controller = Controller::default();
        controller.execute(Command::Load(Source::Html("<h1>Tides</h1>".into())));
        Recorded::shown_by(&mut controller);
        controller.follow("about:blank");
        controller.detach();
        assert_eq!(Recorded::shown_by(&mut controller), ["<h1>Tides</h1>"]);
    }

    #[test]
    fn a_page_that_the_system_ended_comes_back_unless_it_keeps_ending() {
        let view = Recorded::default();
        let mut controller = Controller::default();
        controller.execute(Command::Load(Source::Html("<h1>Tides</h1>".into())));
        controller.attach(view.clone());
        view.0.take();
        let start = Instant::now();
        controller.restore(start);
        assert_eq!(view.0.take(), ["<h1>Tides</h1>"]);
        controller.restore(start + Duration::from_secs(2));
        assert!(view.0.take().is_empty(), "it would go on forever");
        controller.execute(Command::Reload);
        assert_eq!(view.0.take(), ["<h1>Tides</h1>"], "not an empty page");
        controller.execute(Command::Reload);
        assert_eq!(view.0.take(), ["Reload"]);
        controller.restore(start + Duration::from_mins(1));
        assert_eq!(view.0.take(), ["<h1>Tides</h1>"]);
    }

    #[test]
    fn a_page_is_asked_how_far_it_is_scrolled_only_if_someone_wants_to_know() {
        let mut controller = Controller::default();
        controller.execute(url("https://a.example"));
        assert_eq!(Recorded::shown_by(&mut controller), ["https://a.example"]);
        controller.detach();
        controller.follow_scroll();
        controller.follow_scroll();
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["FollowScroll", "https://a.example"]);
        let view = Recorded::default();
        controller.attach(view.clone());
        assert_eq!(view.0.take().len(), 2, "each view is asked");
        controller.follow_scroll();
        assert!(view.0.take().is_empty(), "and only once");
    }

    #[test]
    fn why_a_page_did_not_load_is_told_until_it_loads_again() {
        let page = Page::new();
        let error = LoadError {
            url: "https://a.example".into(),
            message: "no connection".into(),
            code: -6,
        };
        page.load_error.set(Some(error.clone()));
        let is_loading = |is_loading| PageState {
            is_loading,
            ..PageState::default()
        };
        page.update(is_loading(false));
        assert_eq!(page.load_error(), Some(error));
        page.update(is_loading(true));
        assert_eq!(page.load_error(), None);
    }

    #[test]
    fn a_script_for_a_page_that_ends_without_being_shown_returns() {
        let result = signal(None);
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            let is_here = signal(true);
            let page = move || {
                let answer = Page::from_url("https://a.example").evaluate("1 + 1");
                aratu_ui::unowned(|| spawn(async move { result.set(Some(answer.await)) }));
                is_here.set(false);
                column()
            };
            aratu_ui::show(move || is_here.get(), page)
        });
        app.settle();
        assert_eq!(result.get(), Some(Err(Error::NotShown)));
    }

    #[test]
    fn the_result_of_a_script_is_not_changed() {
        for json in [
            "null",
            "[1,2]",
            "{\"a\":[1]}",
            "\"{\\\"aratu: the script failed\"",
        ] {
            assert_eq!(parse_result(json.into()), Ok(json.into()));
        }
    }

    #[test]
    fn an_error_message_can_have_any_character() {
        let message = "Error: \"so\"\n\\ caranguejo é 🦀";
        let code_points: Vec<_> = message
            .chars()
            .map(|character| u32::from(character).to_string())
            .collect();
        let json = format!("{ERROR_PREFIX}{}]}}", code_points.join(","));
        assert_eq!(parse_result(json), Err(Error::Script(message.into())));
    }
}

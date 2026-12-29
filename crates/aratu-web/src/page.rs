use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use aratu_ui::net::Request;
use aratu_ui::{
    Element, Ignorable, Sender, Signal, ask_outside_as, listen_outside_as, native, now, owner,
    signal, unowned, untrack,
};

use crate::address::Place;
use crate::controller::{Command, Controller, Handler};
use crate::event::{LoadError, PageEvent, PageState, Scrolled, Seen};
use crate::script::{self, Error};
use crate::source::Source;
use crate::{platform, view};

/// A web page, which lives as long as the scope that made it. Its getters are reactive. A link to a file
/// that it cannot show, or to another app, opens there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Page {
    url: Signal<String>,
    title: Signal<String>,
    progress: Signal<f32>,
    is_loading: Signal<bool>,
    has_loaded: Signal<bool>,
    can_go_back: Signal<bool>,
    can_go_forward: Signal<bool>,
    scrolled: Signal<Scrolled>,
    seen: Signal<Seen>,
    http_error: Signal<Option<u16>>,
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
            has_loaded: signal(false),
            can_go_back: signal(false),
            can_go_forward: signal(false),
            scrolled: signal(Scrolled::default()),
            seen: signal(Seen::default()),
            http_error: signal(None),
            load_error: signal(None),
            controller: signal(Rc::default()),
        }
    }

    /// Creates a page and loads a URL. iOS and Android only allow `https` by default.
    pub fn from_url(url: impl Into<String>) -> Self {
        let page = Self::new();
        page.load(url.into());
        page
    }

    /// Creates an empty page for a sign-in or a payment. It has no cookies, storage or cache of other pages,
    /// and its own are deleted when it ends. Make it while the screen is described.
    #[track_caller]
    pub fn private() -> Self {
        debug_assert!(
            owner().is_some(),
            "a private `Page` was made in a handler, such as that of a tap, where nothing would end it and \
             delete what it keeps. Make it while the screen is described, and call `page.load(…)` in the \
             handler"
        );
        let page = Self::new();
        page.controller().borrow_mut().store = Some(platform::Store::default());
        page
    }

    /// Returns the element that shows the page. Set its size, and mount only one at a time.
    pub fn element(self) -> Element {
        self.await_page();
        let events = self.hear();
        let view = events.map(|events| view::show(self.controller(), events));
        native(view.unwrap_or_default())
    }

    /// Loads an address, or a `Request`: one by `get` with headers, such as `Authorization`, which are for that
    /// site and not for one that it redirects to, or one by `post` with a `form`.
    #[track_caller]
    pub fn load(self, request: impl Into<Request>) {
        match Source::asking(request.into()) {
            Ok(source) => self.begin(source),
            Err(problem) => debug_assert!(false, "{problem}"),
        }
    }

    pub fn load_html(self, html: impl Into<String>) {
        self.begin(Source::text(html.into(), None));
    }

    /// Loads a text as the page of an address, which is not asked: its links and pictures begin there, and
    /// it counts as one of that site.
    pub fn load_html_at(self, html: impl Into<String>, address: impl Into<String>) {
        self.begin(Source::text(html.into(), Some(address.into())));
    }

    pub fn go_back(self) {
        self.execute(Command::Back);
    }

    pub fn go_forward(self) {
        self.execute(Command::Forward);
    }

    pub fn reload(self) {
        self.await_page();
        self.execute(Command::Reload);
    }

    pub fn stop(self) {
        self.execute(Command::Stop);
    }

    /// Runs JavaScript in the page and returns the value of its last expression as JSON. It waits
    /// until the page is on the screen.
    pub fn evaluate(self, script: impl AsRef<str>) -> impl Future<Output = Result<String, Error>> {
        let script = script.as_ref().to_owned();
        let result = ask_outside_as("script of a web page", script::WRITTEN, |sender| {
            self.execute(Command::Evaluate(script, sender));
        });
        async move { result.await.unwrap_or(Err(Error::NotShown)) }
    }

    /// Keeps the page within these places, such as `https://pay.example` or `https://*.tides.example/help`. Any
    /// other that it is about to go to is not loaded: `handler` gets its address. What the app loads is free.
    #[track_caller]
    pub fn stay_within<R: Ignorable>(
        self,
        places: impl IntoIterator<Item = impl AsRef<str>>,
        handler: impl FnMut(&str) -> R + 'static,
    ) {
        let places = read_all(places, Place::read);
        let controller = self.controller();
        controller.borrow().rules.stay_within(places);
        controller.borrow_mut().add_stop_handler(shared(handler));
    }

    /// Stops the page before it goes to one of these places, such as `my-app://signed-in` or
    /// `https://shop.example/done`. That is not loaded: `handler` gets the whole address.
    #[track_caller]
    pub fn stop_at<R: Ignorable>(
        self,
        places: impl IntoIterator<Item = impl AsRef<str>>,
        handler: impl FnMut(&str) -> R + 'static,
    ) {
        let places = read_all(places, Place::read);
        let controller = self.controller();
        controller.borrow().rules.stop_at(places);
        controller.borrow_mut().add_stop_handler(shared(handler));
    }

    /// Hears each text that a page says by `app.postMessage("…")`, if `name` is `app` and it is of one of these
    /// sites, such as `https://tides.example`. It counts for the pages that load from then on.
    #[track_caller]
    pub fn on_message<R: Ignorable>(
        self,
        name: &str,
        sites: impl IntoIterator<Item = impl AsRef<str>>,
        handler: impl FnMut(&str) -> R + 'static,
    ) {
        let sites = read_all(sites, Place::read_site);
        let controller = self.controller();
        let problem = script::problem_of_name(name).or_else(|| {
            let is_taken = controller.borrow().has_listener(name);
            is_taken.then_some("another `on_message` of this page has it")
        });
        debug_assert!(
            problem.is_none(),
            "{name:?} names nothing in a page: {}",
            problem.unwrap_or_default()
        );
        if problem.is_none() {
            controller
                .borrow_mut()
                .add_listener(name, sites, shared(handler));
        }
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

    /// Returns whether the page is there with its pictures and scripts, also if it is one that tells of an
    /// `http_error`. It is `false` again from the next `load` on, but not for a place in the page, `…/help#low`.
    pub fn has_loaded(self) -> bool {
        self.has_loaded.get()
    }

    pub fn can_go_back(self) -> bool {
        self.can_go_back.get()
    }

    pub fn can_go_forward(self) -> bool {
        self.can_go_forward.get()
    }

    /// Returns how far the page is scrolled, across and down. It is followed from the first call on.
    pub fn scroll_offset(self) -> [f32; 2] {
        self.followed().scrolled.get().offset
    }

    /// Returns how wide and how high all of the page is, as it is shown. It is followed as `scroll_offset` is.
    pub fn content_size(self) -> [f32; 2] {
        self.followed().scrolled.get().content
    }

    /// Returns whether the last line of the page has been in sight since it loaded, for a button that comes after
    /// the terms. It stays so if the page is scrolled back, or gets less room because of the button.
    pub fn has_reached_end(self) -> bool {
        self.followed().seen.get().is_all() && self.has_loaded.get()
    }

    /// Returns the number with which the server refused the page that is shown, such as 404 or 500.
    pub fn http_error(self) -> Option<u16> {
        self.http_error.get()
    }

    /// Returns why the page did not load, until it starts to load again or another one does.
    pub fn load_error(self) -> Option<LoadError> {
        self.load_error.get()
    }

    pub(crate) fn controller(self) -> Rc<RefCell<Controller>> {
        untrack(|| self.controller.get())
    }

    fn execute(self, command: Command) {
        self.controller().borrow_mut().execute(command);
    }

    fn begin(self, source: Source) {
        if let Some(address) = source.address() {
            self.url.set(address.to_owned());
        }
        let is_place_shown = self.controller().borrow().place_shown(&source).is_some();
        if !is_place_shown {
            self.await_page();
            self.http_error.set(None);
        }
        self.load_error.set(None);
        self.execute(Command::Load(source));
    }

    fn await_page(self) {
        self.controller().borrow_mut().awaits_page = true;
        self.has_loaded.set(false);
    }

    fn followed(self) -> Self {
        self.controller().borrow_mut().follow_scroll();
        self
    }

    pub(crate) fn hear(self) -> Option<Sender<PageEvent>> {
        listen_outside_as("web page", PageEvent::WRITTEN, move |event| {
            self.take(event);
        })
    }

    fn take(self, event: PageEvent) {
        match event {
            PageEvent::Changed(state) => self.update(state),
            PageEvent::Arrived { http_error } => {
                self.controller().borrow_mut().awaits_page = false;
                self.has_loaded.set(false);
                self.http_error.set(http_error);
                self.seen.set(Seen::default());
            }
            PageEvent::Finished => {
                let is_of_last_page = self.controller().borrow().awaits_page;
                self.has_loaded.set(!is_of_last_page);
            }
            PageEvent::Failed(error) => {
                self.await_page();
                self.load_error.set(Some(error));
            }
            PageEvent::Scrolled(scrolled) => {
                self.scrolled.set(scrolled);
                self.seen.set(self.seen.get_untracked().with(scrolled));
            }
            PageEvent::Caught { rule, address } => self.tell_of_caught(rule, &address),
            PageEvent::Said { listener, text } => {
                let handler = self.controller().borrow().message_handler(listener);
                tell(handler, &text);
            }
            PageEvent::ProcessEnded => {
                self.await_page();
                self.controller().borrow_mut().restore(now());
            }
        }
    }

    fn tell_of_caught(self, rule: usize, address: &str) {
        let handler = self.controller().borrow().stop_handler(rule);
        tell(handler, address);
    }

    fn update(self, state: PageState) {
        if state.is_loading && !self.is_loading.get_untracked() {
            self.load_error.set(None);
        }
        self.go_along(&state);
        self.title.set(state.title);
        self.progress.set(state.progress);
        self.is_loading.set(state.is_loading);
        self.can_go_back.set(state.can_go_back);
        self.can_go_forward.set(state.can_go_forward);
    }

    // An iPhone has the address of a page before it asks whether that may be loaded. A script may also change
    // the address without loading anything, and then nobody asks.
    fn go_along(self, state: &PageState) {
        let controller = self.controller();
        let caught = controller.borrow().rules.rule_against(&state.url);
        if caught.is_some() && state.is_loading {
            return;
        }
        let is_new = self.url.with_untracked(|url| *url != state.url);
        self.url.set(state.url.clone());
        match caught {
            None => controller.borrow_mut().follow(&state.url),
            Some(rule) if is_new => self.tell_of_caught(rule, &state.url),
            Some(_) => {}
        }
    }
}

fn shared<R: Ignorable>(mut handler: impl FnMut(&str) -> R + 'static) -> Handler {
    Rc::new(RefCell::new(move |text: &str| {
        handler(text);
    }))
}

// What a handler spawns goes on after the page is gone, as after a tap.
fn tell(handler: Option<Handler>, text: &str) {
    if let Some(handler) = handler {
        unowned(|| (handler.borrow_mut())(text));
    }
}

#[track_caller]
fn read_all(
    texts: impl IntoIterator<Item = impl AsRef<str>>,
    read: fn(&str) -> Result<Place, &'static str>,
) -> Vec<Place> {
    let mut places = Vec::new();
    for text in texts {
        let text = text.as_ref();
        match read(text) {
            Ok(place) => places.push(place),
            Err(problem) => debug_assert!(false, "{text:?} names no place of the web: {problem}"),
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column, spawn};

    use super::*;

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
    fn the_end_of_the_last_page_is_not_that_of_the_next_one() {
        let page = Page::from_url("https://a.example");
        let arrive = || page.take(PageEvent::Arrived { http_error: None });
        arrive();
        page.load("https://b.example");
        page.take(PageEvent::Finished);
        assert!(!page.has_loaded());
        arrive();
        page.take(PageEvent::Finished);
        assert!(page.has_loaded());
    }

    #[test]
    fn an_address_that_a_rule_catches_is_not_that_of_a_page_that_loads() {
        let told = signal(Vec::new());
        let page = Page::new();
        page.stop_at(["my-app:", "https://shop.example/done"], move |address| {
            told.update(|all| all.push(address.to_owned()));
        });
        let at = |url: &str, is_loading| {
            page.update(PageState {
                url: url.into(),
                is_loading,
                ..PageState::default()
            });
        };
        at("https://shop.example/pay", false);
        at("my-app://signed-in?code=7", true);
        assert_eq!(page.url(), "https://shop.example/pay");
        assert!(told.get().is_empty(), "the web view asks about it");
        for _ in 0..2 {
            at("https://shop.example/done?order=7", false);
        }
        assert_eq!(page.url(), "https://shop.example/done?order=7");
        assert_eq!(
            told.get(),
            ["https://shop.example/done?order=7"],
            "a script wrote it, and nobody asked"
        );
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
}

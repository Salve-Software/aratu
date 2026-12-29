use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use aratu_ui::{Element, Signal, ask_outside_as, listen_outside_as, native, now, signal, untrack};

use crate::controller::{Command, Controller, Source};
use crate::event::{LoadError, PageEvent, PageState};
use crate::platform;
use crate::script::{self, Error, wrap_script};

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
        let events = listen_outside_as("web page", PageEvent::WRITTEN, move |event| match event {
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
        let result = ask_outside_as("script of a web page", script::WRITTEN, |sender| {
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

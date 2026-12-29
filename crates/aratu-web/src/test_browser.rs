//! The pages of a headless app. They load from the servers of its test, which does in them what a person and
//! their scripts would do.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_system::open_url;
use aratu_ui::net::{Method, Request, Response};
use aratu_ui::{ReplySender, Sender, Task, fetch, on_test_phone, spawn, unowned};

use crate::address::{address_of_link, is_of_the_web, is_same_site};
use crate::controller::{Command, Execute, Listener};
use crate::event::{PageEvent, PageState, Scrolled};
use crate::rules::Rules;
use crate::source::Source;
use crate::{Error, LoadError};

const MOST_REDIRECTS: usize = 20;
const AT_ITS_START: Scrolled = Scrolled {
    offset: [0.0; 2],
    content: [390.0, 2_400.0],
    shown: [390.0, 600.0],
};

type Answerer = Rc<dyn Fn(&str) -> Result<String, Error>>;
type ScriptReply = ReplySender<Result<String, Error>>;

thread_local! {
    static ANSWERER: RefCell<Option<Answerer>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct OnScreen(Vec<Rc<TestPage>>);

/// Taps a link to an address in the page that a headless app shows, for tests: `https://pay.example/done`, or
/// `/done` of the same site. The rules of the page hold, and `net::respond_with` answers for the server.
#[track_caller]
pub fn follow_link(address: &str) {
    let page = page_on_screen("has a link to tap");
    let address = address_of_link(&page.state.borrow().url, address);
    page.go_to(&address);
}

/// Has the page that a headless app shows say something, for tests, as its script does by
/// `app.postMessage("…")`, where `app` is `name`. The app hears it if it named the site of the page.
#[track_caller]
pub fn post_message(name: &str, text: &str) {
    let page = page_on_screen("has a script to say something");
    let listeners = page.listeners.borrow();
    let listener = listeners.iter().find(|listener| listener.name == name);
    let Some(listener) = listener else {
        panic!("no `on_message` of the page has the name {name:?}");
    };
    let url = &page.state.borrow().url;
    if listener.sites.iter().any(|site| site.has(url)) {
        page.events.send(PageEvent::Said {
            listener: listener.number,
            text: text.to_owned(),
        });
    }
}

/// Scrolls the page that a headless app shows to its end, for tests. Each page of a test is four times as
/// high as its element.
#[track_caller]
pub fn scroll_to_end() {
    let page = page_on_screen("can be scrolled");
    let end = AT_ITS_START.content[1] - AT_ITS_START.shown[1];
    page.events.send(PageEvent::Scrolled(Scrolled {
        offset: [0.0, end],
        ..AT_ITS_START
    }));
}

/// Answers the scripts that a headless app runs in its pages, for tests: gets one, and returns its result as
/// JSON. Without it a script has no answer.
pub fn answer_scripts_with(answer: impl Fn(&str) -> Result<String, Error> + 'static) {
    ANSWERER.set(Some(Rc::new(answer)));
}

#[track_caller]
fn page_on_screen(what: &str) -> Rc<TestPage> {
    let page = on_test_phone(|OnScreen(pages)| {
        let mut shown = pages.iter().filter(|page| page.events.is_heard());
        shown.next_back().map(Rc::clone)
    });
    let page = page.unwrap_or_else(|| panic!("no page is on the screen that {what}"));
    let url = page.state.borrow().url.clone();
    assert!(
        page.is_there.get(),
        "the page {url:?} has not loaded, so that nobody finds what {what}: `settle` brings what the \
         server of the test answers"
    );
    page
}

#[derive(Default)]
struct History {
    visited: Vec<Source>,
    at: usize,
}

impl History {
    fn next(&self) -> usize {
        self.visited.len().min(self.at + 1)
    }

    fn leads_within_page(&self, link: &Source) -> bool {
        let page = self.visited.get(self.at);
        page.is_some_and(|page| link.place_in(page).is_some())
    }

    fn enter(&mut self, source: Source, at: usize) {
        if self.visited.get(at) != Some(&source) {
            self.visited.truncate(at);
            self.visited.push(source);
        }
        self.at = at;
    }
}

pub(crate) struct TestPage {
    events: Sender<PageEvent>,
    rules: Rules,
    state: RefCell<PageState>,
    history: RefCell<History>,
    is_there: Cell<bool>,
    under_way: Cell<Option<Task>>,
    listeners: RefCell<Vec<Listener>>,
    unanswered: RefCell<Vec<ScriptReply>>,
}

impl Execute for Rc<TestPage> {
    fn execute(&self, command: Command) {
        match command {
            Command::Load(source) => {
                let next = self.history.borrow().next();
                self.load(source, next);
            }
            Command::GoTo(address) => self.go_to(&address),
            Command::Back => self.turn(-1),
            Command::Forward => self.turn(1),
            Command::Reload => self.turn(0),
            Command::Stop => self.stop(),
            Command::FollowScroll => {}
            Command::Listen(listener) => self.listeners.borrow_mut().push(listener),
            Command::Evaluate(script, reply) => match ANSWERER.with_borrow(Clone::clone) {
                Some(answer) => reply.send(answer(&script)),
                None => self.unanswered.borrow_mut().push(reply),
            },
        }
    }
}

impl TestPage {
    pub(crate) fn open(rules: Rules, events: Sender<PageEvent>) -> Rc<Self> {
        let page = Rc::new(Self {
            events,
            rules,
            state: RefCell::default(),
            history: RefCell::default(),
            is_there: Cell::new(false),
            under_way: Cell::new(None),
            listeners: RefCell::default(),
            unanswered: RefCell::default(),
        });
        on_test_phone(|OnScreen(pages)| pages.push(Rc::clone(&page)));
        page
    }

    pub(crate) fn close(self: &Rc<Self>) {
        self.stop();
        on_test_phone(|OnScreen(pages)| pages.retain(|page| !Rc::ptr_eq(page, self)));
    }

    fn go_to(self: &Rc<Self>, address: &str) {
        if self.rules.catch_and_tell(address, &self.events) {
            return;
        }
        let link = Source::Request(Request::get(address));
        let next = self.history.borrow().next();
        if self.history.borrow().leads_within_page(&link) {
            self.stop();
            self.enter(link, next, address);
        } else if is_of_the_web(address) {
            self.load(link, next);
        } else {
            open_url(address);
        }
    }

    fn turn(self: &Rc<Self>, by: isize) {
        let next = {
            let History { visited, at } = &*self.history.borrow();
            let next = at.checked_add_signed(by);
            next.and_then(|at| Some((visited.get(at)?.clone(), at)))
        };
        if let Some((source, at)) = next {
            self.load(source, at);
        }
    }

    fn stop(&self) {
        if let Some(task) = self.under_way.take() {
            task.cancel();
            self.change(|state| state.is_loading = false);
        }
    }

    fn change(&self, change: impl FnOnce(&mut PageState)) {
        let mut state = self.state.borrow_mut();
        change(&mut state);
        self.events.send(PageEvent::Changed(state.clone()));
    }

    fn load(self: &Rc<Self>, source: Source, at: usize) {
        self.stop();
        self.change(|state| {
            state.is_loading = true;
            state.progress = 0.1;
        });
        let page = Rc::clone(self);
        let task = unowned(|| spawn(async move { page.bring(source, at).await }));
        self.under_way.set(Some(task));
    }

    async fn bring(self: Rc<Self>, source: Source, at: usize) {
        let answer = match &source {
            Source::Request(request) => self.ask(request.clone()).await,
            Source::Html { html, address } => Some(Ok(Response {
                status: 200,
                url: address.clone().unwrap_or_else(|| "about:blank".into()),
                body: html.as_bytes().to_vec(),
                ..Response::default()
            })),
        };
        self.under_way.set(None);
        match answer {
            Some(Ok(answer)) => self.show(source, at, &answer),
            Some(Err(error)) => {
                self.is_there.set(false);
                self.change(|state| state.is_loading = false);
                self.events.send(PageEvent::Failed(error));
            }
            None => self.change(|state| {
                state.is_loading = false;
                state.progress = 1.0;
            }),
        }
    }

    // Nothing comes back if a rule of the app kept the page where it was.
    async fn ask(&self, mut request: Request) -> Option<Result<Response, LoadError>> {
        let failed = |url: String, message: String| {
            Some(Err(LoadError {
                url,
                message,
                code: -1,
            }))
        };
        for _ in 0..MOST_REDIRECTS {
            let answer = match fetch(request.clone()).await {
                Ok(answer) => answer,
                Err(error) => return failed(request.url, error.to_string()),
            };
            let Some(next) = redirected(&request, &answer) else {
                return Some(Ok(answer));
            };
            if self.rules.catch_and_tell(&next.url, &self.events) {
                return None;
            }
            request = next;
        }
        failed(request.url, "it was redirected too often".into())
    }

    fn show(&self, source: Source, at: usize, answer: &Response) {
        let source = match source {
            Source::Request(request) if request.url != answer.url => {
                Source::Request(Request::get(&*answer.url))
            }
            source => source,
        };
        let http_error = Some(answer.status).filter(|status| *status >= 400);
        self.events.send(PageEvent::Arrived { http_error });
        self.events.send(PageEvent::Scrolled(AT_ITS_START));
        self.state.borrow_mut().title = title_in(&String::from_utf8_lossy(&answer.body));
        self.enter(source, at, &answer.url);
        self.is_there.set(true);
        self.events.send(PageEvent::Finished);
    }

    fn enter(&self, source: Source, at: usize, url: &str) {
        let mut history = self.history.borrow_mut();
        history.enter(source, at);
        self.change(|state| {
            url.clone_into(&mut state.url);
            state.progress = 1.0;
            state.is_loading = false;
            state.can_go_back = at > 0;
            state.can_go_forward = at + 1 < history.visited.len();
        });
    }
}

fn redirected(request: &Request, answer: &Response) -> Option<Request> {
    let keeps_method = matches!(answer.status, 307 | 308);
    if !keeps_method && !matches!(answer.status, 301..=303) {
        return None;
    }
    let url = address_of_link(&request.url, answer.header("Location")?);
    let mut next = request.clone();
    if !keeps_method && request.method == Method::Post {
        next = Request::get(&*url);
    }
    if next.method == Method::Get && !is_same_site(&url, &request.url) {
        next.headers.clear();
    }
    next.url = url;
    Some(next)
}

fn title_in(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let title = lower.find("<title>").map(|at| at + "<title>".len());
    let title =
        title.and_then(|start| Some(&html[start..start + lower[start..].find("</title>")?]));
    title.unwrap_or_default().trim().to_owned()
}

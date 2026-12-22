//! Pages of the web among the elements of an app, in the browser the system has for apps.
#![expect(
    unsafe_code,
    reason = "the system's web views are Objective-C and Java"
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod nowhere;

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use aratu_ui::{Element, ReplySender, Signal, listen, native, reply, signal, untrack};

#[cfg(target_os = "android")]
use android as system;
#[cfg(target_vendor = "apple")]
use apple as system;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use nowhere as system;

/// Why a script gave nothing back.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("the page is not on the screen")]
    NotShown,
    #[error("the script failed: {0}")]
    Script(String),
}

/// Where a page comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    Address(String),
    Html(String),
}

/// What a script that failed gives in place of what it would, before the letters of why.
const FAILED: &str = "{\"aratu: the script failed\":[";

/// A script that tells why it fails by itself, in the same way in every browser.
fn guarded(script: &str) -> String {
    let why = "Array.from(String(error), letter => letter.codePointAt(0))";
    format!("try {{\n{script}\n}} catch (error) {{ ({FAILED}...{why}]}}) }}")
}

/// What came of a guarded script by what it gave, written in JSON.
#[cfg_attr(
    not(any(target_vendor = "apple", target_os = "android", test)),
    expect(dead_code, reason = "no script runs where no page is shown")
)]
fn outcome(given: String) -> Result<String, Error> {
    let why = given.strip_prefix(FAILED);
    let Some(why) = why.and_then(|why| why.strip_suffix("]}")) else {
        return Ok(given);
    };
    let letters = why.split(',').filter_map(|letter| letter.parse().ok());
    Err(Error::Script(letters.filter_map(char::from_u32).collect()))
}

/// What is asked of a browser.
#[derive(Debug)]
enum Order {
    Go(Source),
    Back,
    Forward,
    Reload,
    Stop,
    Run(String, ReplySender<Result<String, Error>>),
}

/// What a browser tells of the page it has.
#[derive(Clone, Debug, Default, PartialEq)]
struct News {
    address: String,
    title: String,
    progress: f32,
    loads: bool,
    goes_back: bool,
    goes_forward: bool,
}

/// The browser while the page is on the screen, what was asked of it while it was not, and what it
/// goes back to when it comes again.
#[derive(Default)]
struct Desk {
    browser: Option<system::Browser>,
    orders: Vec<Order>,
    last: Option<Source>,
}

impl Desk {
    fn ask(&mut self, order: Order) {
        if let Order::Go(source) = &order {
            self.last = Some(source.clone());
        }
        match &self.browser {
            Some(browser) => browser.obey(order),
            None => self.orders.push(order),
        }
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "no browser comes where none is shown")
    )]
    fn open(&mut self, browser: system::Browser) {
        let is_told = |order: &Order| matches!(order, Order::Go(_));
        if !self.orders.iter().any(is_told)
            && let Some(last) = self.last.clone()
        {
            browser.obey(Order::Go(last));
        }
        self.orders.drain(..).for_each(|order| browser.obey(order));
        self.browser = Some(browser);
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "no browser leaves where none is shown")
    )]
    fn close(&mut self) {
        self.browser = None;
    }
}

/// A page of the web, or what is told of it. It lasts as long as the scope it was made in.
#[derive(Clone, Copy)]
pub struct Page {
    address: Signal<String>,
    title: Signal<String>,
    progress: Signal<f32>,
    loads: Signal<bool>,
    goes_back: Signal<bool>,
    goes_forward: Signal<bool>,
    desk: Signal<Rc<RefCell<Desk>>>,
}

impl Default for Page {
    fn default() -> Self {
        Self::new()
    }
}

impl Page {
    /// An empty page.
    pub fn new() -> Self {
        Self {
            address: signal(String::new()),
            title: signal(String::new()),
            progress: signal(0.0),
            loads: signal(false),
            goes_back: signal(false),
            goes_forward: signal(false),
            desk: signal(Rc::default()),
        }
    }

    /// The page at an address, which both phones want to be of `https`.
    pub fn at(address: impl Into<String>) -> Self {
        let page = Self::new();
        page.load(address);
        page
    }

    /// The element that shows the page, in one place at a time; give it a size, or have it `grow`.
    pub fn element(self) -> Element {
        let news = listen(move |news: News| self.hear(news));
        let desk = untrack(|| self.desk.get());
        native(system::view(desk, news))
    }

    fn hear(self, news: News) {
        if news.address.contains("://") {
            let desk = untrack(|| self.desk.get());
            desk.borrow_mut().last = Some(Source::Address(news.address.clone()));
        }
        self.address.set(news.address);
        self.title.set(news.title);
        self.progress.set(news.progress);
        self.loads.set(news.loads);
        self.goes_back.set(news.goes_back);
        self.goes_forward.set(news.goes_forward);
    }

    fn ask(self, order: Order) {
        let desk = untrack(|| self.desk.get());
        desk.borrow_mut().ask(order);
    }

    /// Goes to an address.
    pub fn load(self, address: impl Into<String>) {
        let address = address.into();
        self.address.set(address.clone());
        self.ask(Order::Go(Source::Address(address)));
    }

    /// Shows a page written in HTML, which is at no address.
    pub fn show(self, html: impl Into<String>) {
        self.ask(Order::Go(Source::Html(html.into())));
    }

    pub fn back(self) {
        self.ask(Order::Back);
    }

    pub fn forward(self) {
        self.ask(Order::Forward);
    }

    pub fn reload(self) {
        self.ask(Order::Reload);
    }

    pub fn stop(self) {
        self.ask(Order::Stop);
    }

    /// Runs a script in the page, once it is on the screen, and gives what its last expression is,
    /// written in JSON. What it declares with `let`, `const` or `class` ends with it.
    pub fn run(self, script: impl AsRef<str>) -> impl Future<Output = Result<String, Error>> {
        let (replier, came) = reply();
        self.ask(Order::Run(guarded(script.as_ref()), replier));
        async move { came.await.unwrap_or(Err(Error::NotShown)) }
    }

    /// Where the page is: the address it was asked for, until the server says otherwise. Reactive,
    /// as all that is told of the page.
    pub fn address(self) -> String {
        self.address.get()
    }

    pub fn title(self) -> String {
        self.title.get()
    }

    /// How much of the page has come, from 0 to 1.
    pub fn progress(self) -> f32 {
        self.progress.get()
    }

    pub fn is_loading(self) -> bool {
        self.loads.get()
    }

    pub fn can_go_back(self) -> bool {
        self.goes_back.get()
    }

    pub fn can_go_forward(self) -> bool {
        self.goes_forward.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_script_gives_is_left_as_it_is() {
        for given in [
            "null",
            "[1,2]",
            "{\"a\":[1]}",
            "\"{\\\"aratu: the script failed\"",
        ] {
            assert_eq!(outcome(given.into()), Ok(given.into()));
        }
    }

    #[test]
    fn why_a_script_fails_is_read_whatever_it_is_written_with() {
        let why = "Error: \"so\"\n\\ caranguejo é 🦀";
        let letters: Vec<_> = why
            .chars()
            .map(|letter| u32::from(letter).to_string())
            .collect();
        let given = format!("{FAILED}{}]}}", letters.join(","));
        assert_eq!(outcome(given), Err(Error::Script(why.into())));
    }
}

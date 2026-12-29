//! A small web browser. The page is a native view, and the app draws the bar and the sheet. A page can be
//! opened apart: it knows nothing of the others, leaves nothing behind and stays within its site.

mod bar;
mod look;
mod over;
mod sheet;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::time::Duration;

use aratu::net::Request;
use aratu::web::Page;
use aratu::{
    Config, Element, Error, Rgba, Signal, after, column, on_back, one_of, show, signal, spawn,
};
use support::{Arguments, script};

use look::DARK_BACKGROUND;

const USAGE: &str = "\
  --url URL        page to open first";

const HOME: &str = "https://mangrove.example/";
const HOME_PAGE: &str = include_str!("../pages/home.html");
const COUNT_WORDS: &str = "document.body.innerText.trim().split(/\\s+/).length";

const SCRIPT_INTERVAL: Duration = Duration::from_millis(1_200);
const NOTICE_TIME: Duration = Duration::from_secs(3);

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let url: Option<String> = arguments.option("--url");
    let options = arguments.finish(USAGE);
    let is_scripted = options.auto;
    let config = Config {
        title: "Aratu: browser".into(),
        size: (420.0, 760.0),
        background: Rgba::hex(0xf8fafc),
        dark_background: Some(DARK_BACKGROUND),
        ..Config::default()
    };
    let url = RefCell::new(url);
    options.run(config, move || {
        browsing(move |browser| {
            if let Some(url) = url.take() {
                browser.page.load(request_of(&url));
            }
            if is_scripted {
                script::every(SCRIPT_INTERVAL, move |_| browser.toggle_sheet());
            }
        })
    })
}

fn browsing(prepare: impl Fn(Browser) + 'static) -> Element {
    let way = signal(Way::Usual);
    one_of(way, move |_| {
        let browser = Browser::new(way);
        prepare(browser);
        screen(browser)
    })
}

#[derive(Clone, PartialEq)]
enum Way {
    Usual,
    Apart(String),
}

#[derive(Clone, Copy)]
struct Browser {
    page: Page,
    way: Signal<Way>,
    notice: Signal<String>,
    has_sheet: Signal<bool>,
    word_count: Signal<Option<String>>,
}

impl Browser {
    fn new(way: Signal<Way>) -> Self {
        let notice = signal(String::new());
        let page = match way.get_untracked() {
            Way::Usual => usual_page(notice),
            Way::Apart(address) => page_apart(&address, notice),
        };
        Self {
            page,
            way,
            notice,
            has_sheet: signal(false),
            word_count: signal(None),
        }
    }

    fn open_sheet(self) {
        self.word_count.set(None);
        self.has_sheet.set(true);
        spawn(async move {
            let count = self.page.evaluate(COUNT_WORDS).await;
            let count = count.unwrap_or_else(|error| error.to_string());
            self.word_count.set(Some(count));
        });
    }

    fn toggle_sheet(self) {
        if self.has_sheet.get_untracked() {
            self.has_sheet.set(false);
        } else {
            self.open_sheet();
        }
    }
}

fn usual_page(notice: Signal<String>) -> Page {
    let page = Page::new();
    page.on_message("app", [HOME], move |name| {
        tell(notice, format!("{name} signed the visitors' book"));
    });
    page.stop_at(["mangrove:"], move |address| {
        tell(notice, format!("Stopped before {address}"));
    });
    page.load_html_at(HOME_PAGE, HOME);
    page
}

fn page_apart(address: &str, notice: Signal<String>) -> Page {
    let page = Page::private();
    page.stay_within([site_of(address)], move |address| {
        tell(notice, format!("Stopped before {address}"));
    });
    page.load(request_of(address));
    page
}

fn tell(notice: Signal<String>, text: String) {
    notice.set(text.clone());
    after(NOTICE_TIME, move || {
        if notice.get_untracked() == text {
            notice.set(String::new());
        }
    });
}

fn site_of(address: &str) -> &str {
    let host = address.find("://").map_or(0, |colon| colon + 3);
    let end = address[host..].find(['/', '?', '#']);
    &address[..end.map_or(address.len(), |end| host + end)]
}

// `localhost:8000/check card=7` sends a form, and an address alone is asked not to track its reader.
fn request_of(typed: &str) -> Request {
    let mut words = typed.split_whitespace();
    let address = with_scheme(words.next().unwrap_or_default());
    let fields: Vec<_> = words.filter_map(|word| word.split_once('=')).collect();
    if fields.is_empty() {
        Request::get(address).header("DNT", "1")
    } else {
        Request::post(address, "").form(fields)
    }
}

fn with_scheme(address: &str) -> String {
    if address.contains("://") {
        address.to_owned()
    } else {
        format!("https://{address}")
    }
}

fn screen(browser: Browser) -> Element {
    let Browser {
        page, has_sheet, ..
    } = browser;
    on_back(move || page.can_go_back(), move || page.go_back());
    on_back(has_sheet, move || has_sheet.set(false));
    let sheet = show(
        move || has_sheet.get(),
        move || sheet::sheet_over_scrim(browser),
    );
    column()
        .fill()
        .child(bar::toolbar(browser))
        .child(bar::progress_bar(page))
        .child(bar::notice(browser))
        .child(over::page_with_what_is_over_it(page))
        .child(sheet.absolute().inset(0.0))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

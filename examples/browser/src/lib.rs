//! A small web browser. The page is a native view, and the app draws the bar and the sheet.

mod bar;
mod look;
mod over;
mod sheet;

use std::time::Duration;

use aratu::web::Page;
use aratu::{Config, Element, Error, Rgba, Signal, column, on_back, show, signal, spawn};
use support::{Arguments, script};

use look::DARK_BACKGROUND;

const USAGE: &str = "\
  --url URL        page to open first";

const HOME_PAGE: &str = include_str!("../pages/home.html");
const COUNT_WORDS: &str = "document.body.innerText.trim().split(/\\s+/).length";

const SCRIPT_INTERVAL: Duration = Duration::from_millis(1_200);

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
    options.run(config, move || {
        let browser = Browser::new();
        if let Some(url) = url {
            browser.page.load(url);
        }
        if is_scripted {
            script::every(SCRIPT_INTERVAL, move |_| browser.toggle_sheet());
        }
        screen(browser)
    })
}

#[derive(Clone, Copy)]
struct Browser {
    page: Page,
    has_sheet: Signal<bool>,
    word_count: Signal<Option<String>>,
}

impl Browser {
    fn new() -> Self {
        let page = Page::new();
        page.load_html(HOME_PAGE);
        Self {
            page,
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

fn with_scheme(address: &str) -> String {
    let address = address.trim();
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
        .child(over::page_with_what_is_over_it(page))
        .child(sheet.absolute().inset(0.0))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

#[cfg(test)]
mod tests {
    use aratu::Headless;

    use super::*;

    #[test]
    fn an_address_gets_a_scheme_if_it_has_none() {
        assert_eq!(with_scheme(" aratu.dev "), "https://aratu.dev");
        assert_eq!(
            with_scheme("http://localhost:8000"),
            "http://localhost:8000"
        );
    }

    #[test]
    fn the_sheet_opens_over_the_page_and_closes() {
        let mut app = Headless::new(400.0, 800.0, 1.0, || screen(Browser::new()));
        app.tap("More");
        app.settle();
        assert!(app.find("Counting its words").is_some());
        app.tap("Done");
        app.settle();
        assert!(app.find("Done").is_none());
        app.tap("More");
        app.settle();
        assert!(app.go_back());
        app.settle();
        assert!(app.find("Done").is_none());
    }
}

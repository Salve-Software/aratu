//! A small web browser. The page is a native view, and the app draws the bar and the sheet.

use std::time::Duration;

use aratu_ui::{
    Config, Corners, Element, Error, Icon, Insets, Justify, Keyboard, Rgba, Shadow, Signal, Spring,
    Transition, Weight, column, icon, light_dark, row, safe_area, show, signal, spawn, text,
    text_input,
};
use aratu_web::Page;
use support::{Arguments, script};

const USAGE: &str = "\
  --url URL        page to open first";

const BACK: Icon = Icon::new(include_str!("../icons/back.svg"));
const FORWARD: Icon = Icon::new(include_str!("../icons/forward.svg"));
const RELOAD: Icon = Icon::new(include_str!("../icons/reload.svg"));
const STOP: Icon = Icon::new(include_str!("../icons/stop.svg"));
const MORE: Icon = Icon::new(include_str!("../icons/more.svg"));

const HOME_PAGE: &str = include_str!("../pages/home.html");
const COUNT_WORDS: &str = "document.body.innerText.trim().split(/\\s+/).length";

const ACCENT: Rgba = Rgba::hex(0x0d9488);
const DARK_BACKGROUND: Rgba = Rgba::hex(0x0f172a);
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

fn text_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x0f172a), Rgba::hex(0xe2e8f0))
}

fn muted_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x475569), Rgba::hex(0x94a3b8))
}

fn field_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0xe2e8f0), Rgba::hex(0x1e293b))
}

fn with_scheme(address: &str) -> String {
    let address = address.trim();
    if address.contains("://") {
        address.to_owned()
    } else {
        format!("https://{address}")
    }
}

fn icon_button(
    image: impl Fn() -> Icon + 'static,
    label: &str,
    is_enabled: impl Fn() -> bool + Copy + 'static,
    on_tap: impl Fn() + 'static,
) -> Element {
    row()
        .size(40.0, 40.0)
        .center()
        .on_tap(move || {
            if is_enabled() {
                on_tap();
            }
        })
        .accessibility_label(label)
        .accessibility_disabled(move || !is_enabled())
        .opacity(move || if is_enabled() { 1.0 } else { 0.3 })
        .child(icon(image).font_size(22.0).color(text_color()))
}

fn address_field(page: Page) -> Element {
    let address = text_input(signal(String::new()))
        .placeholder("Search the web by address")
        .keyboard(Keyboard::Url)
        .on_submit(move |address| page.load(with_scheme(address)))
        .font_size(16.0)
        .color(text_color())
        .grow(1.0);
    row()
        .flex(1.0)
        .height(40.0)
        .center()
        .padding_edges(Insets::horizontal(12.0))
        .radius(10.0)
        .background(field_color())
        .child(address)
}

fn toolbar(browser: Browser) -> Element {
    let page = browser.page;
    let back = icon_button(
        || BACK,
        "Back",
        move || page.can_go_back(),
        move || page.go_back(),
    );
    let forward = icon_button(
        || FORWARD,
        "Forward",
        move || page.can_go_forward(),
        move || page.go_forward(),
    );
    let reload = icon_button(
        move || if page.is_loading() { STOP } else { RELOAD },
        "Load again",
        || true,
        move || {
            if page.is_loading() {
                page.stop();
            } else {
                page.reload();
            }
        },
    );
    let more = icon_button(|| MORE, "More", || true, move || browser.open_sheet());
    row()
        .center()
        .shrink(0.0)
        .padding_edges(|| {
            let covered = Insets {
                bottom: 0.0,
                ..safe_area()
            };
            covered + Insets::vertical(6.0) + Insets::horizontal(4.0)
        })
        .child(back)
        .child(forward)
        .child(address_field(page))
        .child(reload)
        .child(more)
}

fn progress_bar(page: Page) -> Element {
    let loaded = row()
        .width_fraction(move || page.progress().clamp(0.0, 1.0))
        .background(ACCENT)
        .opacity(move || if page.is_loading() { 1.0 } else { 0.0 });
    row()
        .height(2.0)
        .shrink(0.0)
        .background(field_color())
        .child(loaded)
}

fn sheet(browser: Browser) -> Element {
    let title = text(move || {
        let title = browser.page.title();
        if title.is_empty() {
            "Untitled page".to_owned()
        } else {
            title
        }
    });
    let word_count = text(move || match browser.word_count.get() {
        Some(count) => format!("{count} words"),
        None => "Counting its words".to_owned(),
    });
    let done = row()
        .height(48.0)
        .center()
        .justify(Justify::Center)
        .radius(12.0)
        .background(ACCENT)
        .on_tap(move || browser.has_sheet.set(false))
        .child(
            text("Done")
                .font_size(17.0)
                .weight(Weight::SEMIBOLD)
                .color(Rgba::WHITE),
        );
    column()
        .absolute()
        .left(0.0)
        .right(0.0)
        .bottom(0.0)
        .gap(8.0)
        .padding_edges(|| {
            let covered = Insets {
                top: 0.0,
                ..safe_area()
            };
            covered + Insets::all(20.0)
        })
        .radius(22.0)
        .corners(Corners::TOP)
        .background(light_dark(Rgba::WHITE, Rgba::hex(0x1e293b)))
        .shadow(Shadow {
            color: Rgba::new(15, 23, 42, 60),
            blur: 24.0,
            offset: [0.0, -4.0],
            spread: 0.0,
        })
        .transition(
            Transition::still()
                .slide([0.0, 1.0])
                .spring(Spring::new(3.0, 1.0)),
        )
        .child(title.font_size(22.0).bold().color(text_color()))
        .child(word_count.font_size(15.0).color(muted_color()))
        .child(row().height(8.0))
        .child(done)
}

fn sheet_over_scrim(browser: Browser) -> Element {
    let scrim = row()
        .absolute()
        .inset(0.0)
        .background(Rgba::new(15, 23, 42, 110))
        .on_tap(move || browser.has_sheet.set(false))
        .transition(Transition::fade());
    column()
        .absolute()
        .inset(0.0)
        .child(scrim)
        .child(sheet(browser))
}

fn screen(browser: Browser) -> Element {
    let sheet = show(
        move || browser.has_sheet.get(),
        move || sheet_over_scrim(browser),
    );
    column()
        .fill()
        .child(toolbar(browser))
        .child(progress_bar(browser.page))
        .child(browser.page.element().flex(1.0))
        .child(sheet.absolute().inset(0.0))
}

aratu_ui::android_main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

#[cfg(test)]
mod tests {
    use aratu_ui::Headless;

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
    }
}

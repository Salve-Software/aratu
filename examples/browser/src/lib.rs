//! A small browser. The page is the system's; the bar, the line that says how much of the page came
//! and the sheet that comes over it are drawn by the app.

use std::time::Duration;

use aratu_ui::{
    Appearance, Config, Corners, Element, Icon, Insets, Keyboard, Rgba, Shadow, Signal, Spring,
    Transition, Weight, after, appearance, column, icon, row, safe_area, show, signal, spawn, text,
    text_input,
};
use aratu_web::Page;

const BACK: Icon = Icon::new(include_str!("../icons/back.svg"));
const FORWARD: Icon = Icon::new(include_str!("../icons/forward.svg"));
const RELOAD: Icon = Icon::new(include_str!("../icons/reload.svg"));
const STOP: Icon = Icon::new(include_str!("../icons/stop.svg"));
const MORE: Icon = Icon::new(include_str!("../icons/more.svg"));
const HOME: &str = include_str!("../pages/home.html");
const ACCENT: Rgba = Rgba::hex(0x0d9488);
/// What the page is asked for the sheet to say.
const COUNT: &str = "document.body.innerText.trim().split(/\\s+/).length";
/// How long what the app does by itself takes from one thing to the next.
const PACE: Duration = Duration::from_millis(1_200);

/// A page, whether the sheet is over it, and how many words the sheet says it has.
#[derive(Clone, Copy)]
pub struct Browser {
    pub page: Page,
    pub sheet: Signal<bool>,
    pub words: Signal<Option<String>>,
}

impl Browser {
    /// A browser at the page the app has with it.
    pub fn at_home() -> Self {
        let page = Page::new();
        page.load_html(HOME);
        Self {
            page,
            sheet: signal(false),
            words: signal(None),
        }
    }

    fn open_sheet(self) {
        self.words.set(None);
        self.sheet.set(true);
        spawn(async move {
            let count = self.page.evaluate(COUNT).await;
            self.words
                .set(Some(count.unwrap_or_else(|error| error.to_string())));
        });
    }
}

/// Opens the sheet and puts it away, over and over.
pub fn go_through(browser: Browser) {
    after(PACE, move || {
        match browser.sheet.get_untracked() {
            true => browser.sheet.set(false),
            false => browser.open_sheet(),
        }
        go_through(browser);
    });
}

fn shade(light: u32, dark: u32) -> impl Fn() -> Rgba + Copy {
    move || {
        Rgba::hex(match appearance() {
            Appearance::Light => light,
            Appearance::Dark => dark,
        })
    }
}

/// An address as it is written by hand, which may lack what says how to get there.
fn whole(written: &str) -> String {
    let written = written.trim();
    match written.contains("://") {
        true => written.to_owned(),
        false => format!("https://{written}"),
    }
}

fn button(
    shown: impl Fn() -> Icon + 'static,
    says: &str,
    works: impl Fn() -> bool + Copy + 'static,
    tapped: impl Fn() + 'static,
) -> Element {
    row()
        .size(40.0, 40.0)
        .center()
        .on_tap(move || {
            if works() {
                tapped();
            }
        })
        .accessibility_label(says)
        .accessibility_disabled(move || !works())
        .opacity(move || if works() { 1.0 } else { 0.3 })
        .child(icon(shown).font_size(22.0).color(shade(0x0f172a, 0xe2e8f0)))
}

fn bar(browser: Browser) -> Element {
    let page = browser.page;
    let written = signal(String::new());
    let address = text_input(written)
        .placeholder("Search the web by address")
        .keyboard(Keyboard::Url)
        .on_submit(move |address| page.load(whole(address)))
        .font_size(16.0)
        .color(shade(0x0f172a, 0xe2e8f0))
        .grow(1.0);
    let field = row()
        .flex(1.0)
        .height(40.0)
        .center()
        .padding_edges(Insets {
            left: 12.0,
            right: 12.0,
            ..Insets::default()
        })
        .radius(10.0)
        .background(shade(0xe2e8f0, 0x1e293b))
        .child(address);
    let turn = move || if page.is_loading() { STOP } else { RELOAD };
    let turned = move || match page.is_loading() {
        true => page.stop(),
        false => page.reload(),
    };
    row()
        .center()
        .shrink(0.0)
        .padding_edges(|| {
            let Insets {
                top, left, right, ..
            } = safe_area();
            Insets {
                top: top + 6.0,
                right: right + 4.0,
                bottom: 6.0,
                left: left + 4.0,
            }
        })
        .child(button(
            || BACK,
            "Back",
            move || page.can_go_back(),
            move || page.go_back(),
        ))
        .child(button(
            || FORWARD,
            "Forward",
            move || page.can_go_forward(),
            move || page.go_forward(),
        ))
        .child(field)
        .child(button(turn, "Load again", || true, turned))
        .child(button(
            || MORE,
            "More",
            || true,
            move || browser.open_sheet(),
        ))
}

/// How much of the page came, as a line that is there while it does.
fn progress(page: Page) -> Element {
    let part = move || page.progress().clamp(0.0, 1.0);
    row()
        .height(2.0)
        .shrink(0.0)
        .background(shade(0xe2e8f0, 0x1e293b))
        .child(
            row()
                .width_fraction(part)
                .background(ACCENT)
                .opacity(move || if page.is_loading() { 1.0 } else { 0.0 }),
        )
}

fn sheet(browser: Browser) -> Element {
    let page = browser.page;
    let line = |words: Element| words.color(shade(0x475569, 0x94a3b8)).font_size(15.0);
    let title = text(move || match page.title() {
        title if title.is_empty() => String::from("A page with no title"),
        title => title,
    });
    let count = text(move || match browser.words.get() {
        Some(count) => format!("{count} words"),
        None => String::from("Counting its words"),
    });
    let done = row()
        .height(48.0)
        .center()
        .justify(aratu_ui::Justify::Center)
        .radius(12.0)
        .background(ACCENT)
        .on_tap(move || browser.sheet.set(false))
        .child(
            text("Done")
                .font_size(17.0)
                .weight(Weight::SEMIBOLD)
                .color(Rgba::hex(0xffffff)),
        );
    let paper = column()
        .absolute()
        .left(0.0)
        .right(0.0)
        .bottom(0.0)
        .gap(8.0)
        .padding_edges(|| {
            let under_the_top = Insets {
                top: 0.0,
                ..safe_area()
            };
            under_the_top + Insets::all(20.0)
        })
        .radius(22.0)
        .corners(Corners::TOP)
        .background(shade(0xffffff, 0x1e293b))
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
        .child(
            title
                .font_size(22.0)
                .bold()
                .color(shade(0x0f172a, 0xf1f5f9)),
        )
        .child(line(count))
        .child(row().height(8.0))
        .child(done);
    let shadow = row()
        .absolute()
        .inset(0.0)
        .background(Rgba::new(15, 23, 42, 110))
        .on_tap(move || browser.sheet.set(false))
        .transition(Transition::fade());
    column().absolute().inset(0.0).child(shadow).child(paper)
}

pub fn screen(browser: Browser) -> Element {
    column()
        .fill()
        .child(bar(browser))
        .child(progress(browser.page))
        .child(browser.page.element().flex(1.0))
        .child(
            show(move || browser.sheet.get(), move || sheet(browser))
                .absolute()
                .inset(0.0),
        )
}

pub fn config() -> Config {
    Config {
        title: "Aratu: browser".into(),
        size: (420.0, 760.0),
        background: Rgba::hex(0xf8fafc),
        dark_background: Some(Rgba::hex(0x0f172a)),
        ..Config::default()
    }
}

aratu_ui::android_main!(|| aratu_ui::run(config(), || {
    let browser = Browser::at_home();
    if option_env!("ARATU_SCRIPT") == Some("--auto") {
        go_through(browser);
    }
    screen(browser)
}));

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use aratu_ui::Headless;

    use super::*;

    #[test]
    fn an_address_written_by_hand_is_made_whole() {
        assert_eq!(whole(" aratu.dev "), "https://aratu.dev");
        assert_eq!(whole("http://localhost:8000"), "http://localhost:8000");
    }

    #[test]
    fn the_sheet_comes_over_the_page_and_is_put_away() {
        let kept = Rc::new(Cell::new(None));
        let made = Rc::clone(&kept);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let browser = Browser::at_home();
            made.set(Some(browser));
            screen(browser)
        });
        let browser = kept.get().expect("a browser");
        app.tap("More");
        app.settle();
        assert!(browser.sheet.get());
        assert!(app.read().iter().any(|read| read == "Counting its words"));
        app.tap("Done");
        app.settle();
        assert!(!browser.sheet.get());
        assert!(!app.read().iter().any(|read| read == "Done"));
    }
}

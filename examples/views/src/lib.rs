//! Views of the system inside of a list that the app draws. A drag that a view cannot follow moves
//! the list, and a touch that it does not want is for the element around it.

#[cfg(target_os = "android")]
#[path = "android.rs"]
mod platform;
#[cfg(target_vendor = "apple")]
#[path = "apple.rs"]
mod platform;
#[cfg(not(any(target_os = "android", target_vendor = "apple")))]
#[path = "unsupported.rs"]
mod platform;

use std::iter;

use aratu::components::{Theme, body, caption, card, heading, nav_bar};
use aratu::web::Page;
use aratu::{Config, Element, Error, Insets, column, native, safe_area, scroll, signal};
use support::Arguments;

const LINES_OF_LONG_PAGE: usize = 60;
const ROWS: usize = 30;

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let theme = Theme::default();
    let config = Config {
        title: "Aratu: views".into(),
        size: (420.0, 860.0),
        background: theme.light.background,
        dark_background: Some(theme.dark.background),
        ..Config::default()
    };
    options.run(config, app)
}

fn app() -> Element {
    let content = column()
        .shrink(0.0)
        .gap(16.0)
        .child(volume())
        .child(greeting())
        .child(page("A page that fits", &paragraphs(1)))
        .child(page("A longer page", &paragraphs(LINES_OF_LONG_PAGE)))
        .child(output())
        .children((1..=ROWS).map(|row| body(format!("Row {row}")).height(40.0)))
        .padding_edges(|| {
            let sides = Insets {
                top: 0.0,
                ..safe_area()
            };
            sides + Insets::all(16.0)
        });
    column()
        .fill()
        .child(nav_bar("Views"))
        .child(scroll().flex(1.0).child(content))
}

fn volume() -> Element {
    let slider = native(platform::slider()).height(40.0);
    card().child(heading("Volume")).child(slider)
}

fn output() -> Element {
    let menu = native(platform::menu(&["Speaker", "Headphones", "Television"])).height(48.0);
    card().child(heading("Output")).child(menu)
}

fn greeting() -> Element {
    let taps = signal(0);
    card()
        .on_tap(move || taps.update(|taps| *taps += 1))
        .child(native(platform::label("A label of the system")).height(24.0))
        .child(caption(move || format!("Tapped {} times", taps.get())))
}

fn page(title: &'static str, html: &str) -> Element {
    let page = Page::new();
    page.load_html(html);
    card()
        .child(heading(title))
        .child(page.element().height(160.0).radius(8.0))
}

fn paragraphs(count: usize) -> String {
    let head = "<meta name=viewport content='width=device-width'><style>
        body { margin: 12px; font: 16px sans-serif; background: #fef3c7; color: #451a03 }
        @media (prefers-color-scheme: dark) { body { background: #451a03; color: #fef3c7 } }
    </style>";
    let lines = (1..=count).map(|line| format!("<p>Line {line}</p>"));
    iter::once(head.into()).chain(lines).collect()
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

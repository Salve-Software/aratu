//! The ready-made components: a page with each control, a form and a page of settings.

mod controls;
mod dates;
mod form;
mod settings;
#[cfg(test)]
mod tests;

use aratu::components::{Theme, tab_view, toast};
use aratu::{
    Config, Element, Error, Icon, Insets, Signal, column, safe_area, saved, scroll, signal,
};
use support::Arguments;

const CONTROLS: Icon = Icon::new(include_str!("../icons/controls.svg"));
const FORM: Icon = Icon::new(include_str!("../icons/form.svg"));
const SETTINGS: Icon = Icon::new(include_str!("../icons/settings.svg"));

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let theme = Theme::default();
    let config = Config {
        title: "Aratu: components".into(),
        size: (420.0, 860.0),
        background: theme.light.background,
        dark_background: Some(theme.dark.background),
        ..Config::default()
    };
    options.run(config, app)
}

type Message = Signal<Option<String>>;

fn app() -> Element {
    let selected = saved("tab", 0);
    let message: Message = signal(None);
    let tabs = tab_view(selected)
        .tab(CONTROLS, "Controls", move || controls::screen(message))
        .tab(FORM, "Form", move || form::screen(message))
        .tab(SETTINGS, "Settings", settings::screen);
    column().fill().child(tabs).child(toast(message))
}

fn page(bar: impl Into<Element>, content: Element) -> Element {
    let inside = content.shrink(0.0).padding_edges(|| {
        let covered = Insets {
            top: 0.0,
            ..safe_area()
        };
        covered + Insets::all(16.0)
    });
    column()
        .fill()
        .child(bar)
        .child(scroll().flex(1.0).child(inside))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

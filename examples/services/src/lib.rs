//! What an app asks of the system: notifications, the camera, an account, sharing, vibration and
//! the disk.

mod account;
mod camera;
mod notifications;
mod permission;
mod system;
#[cfg(test)]
mod tests;

use aratu::components::{Theme, card, heading, nav_bar, separator, toast};
use aratu::{
    Config, Element, Error, Insets, Signal, Stack, column, on_link, safe_area, scroll, signal,
    stack,
};
use support::Arguments;

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let theme = Theme::default();
    let config = Config {
        title: "Aratu: services".into(),
        size: (420.0, 860.0),
        background: theme.light.background,
        dark_background: Some(theme.dark.background),
        ..Config::default()
    };
    options.run(config, app)
}

type Message = Signal<Option<String>>;

#[derive(Clone, Copy)]
enum Screen {
    Overview,
    Viewfinder,
}

fn app() -> Element {
    let message: Message = signal(None);
    on_link(move |link| message.set(Some(format!("Opened by {link}"))));
    let screens = Stack::new(Screen::Overview);
    let screen = stack(screens, move |screen| match screen {
        Screen::Overview => overview(message, screens),
        Screen::Viewfinder => camera::viewfinder(message, screens),
    });
    column().fill().child(screen).child(toast(message))
}

fn overview(message: Message, screens: Stack<Screen>) -> Element {
    let sections = column()
        .gap(24.0)
        .child(notifications::section_with(message))
        .child(camera::section_with(message, screens))
        .child(account::section_with(message))
        .children(system::sections(message));
    let content = sections.shrink(0.0).padding_edges(|| {
        let sides = Insets {
            top: 0.0,
            ..safe_area()
        };
        sides + Insets::all(16.0)
    });
    column()
        .fill()
        .child(nav_bar("Services"))
        .child(scroll().flex(1.0).child(content))
}

fn section(title: &'static str, rows: impl IntoIterator<Item = Element>) -> Element {
    let rows = rows.into_iter().enumerate();
    let lines = rows.flat_map(|(at, row)| [(at > 0).then(separator), Some(row)]);
    column()
        .gap(8.0)
        .child(heading(title))
        .child(card().padding(0.0).gap(0.0).children(lines.flatten()))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

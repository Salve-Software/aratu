//! What an app asks of the system: notifications, the camera, an account, sharing, vibration and
//! the disk.

mod account;
mod camera;
mod device;
mod notifications;
mod permission;
mod system;
#[cfg(test)]
mod tests;

use aratu::components::{Theme, card, heading, page, separator, toast};
use aratu::{Config, Element, Error, Signal, Stack, column, on_link, signal, stack};
use support::Arguments;

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let config = Config {
        title: "Aratu: services".into(),
        size: (420.0, 860.0),
        ..Theme::default().config()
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
        Screen::Viewfinder => camera::viewfinder(message),
    });
    column().fill().child(screen).child(toast(message))
}

fn overview(message: Message, screens: Stack<Screen>) -> Element {
    page("Services")
        .gap(24.0)
        .child(notifications::section_with(message))
        .child(camera::section_with(message, screens))
        .child(account::section_with(message))
        .children(system::sections(message))
        .child(device::device())
        .into()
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

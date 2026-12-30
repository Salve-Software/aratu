//! What an app asks of the system: notifications, the camera, codes, an account, who holds the phone and
//! where it is, sound, the microphone, sharing, pictures, files, contacts, the calendar, transfers, vibration and the disk.

mod account;
mod bill;
mod camera;
mod codes;
mod device;
mod files;
mod note;
mod notifications;
mod owner;
mod people;
mod permission;
mod pictures;
mod place;
mod sound;
mod system;
#[cfg(test)]
mod tests;
mod transfers;

use aratu::components::{Theme, card, heading, page, toast};
use aratu::pdf::Document;
use aratu::system::on_storage_error;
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

#[derive(Clone)]
enum Screen {
    Overview,
    Viewfinder,
    Bill(Document),
}

fn app() -> Element {
    let message: Message = signal(None);
    on_link(move |link| message.set(Some(format!("Opened by {link}"))));
    on_storage_error(move |error| message.set(Some(error.to_string())));
    let screens = Stack::new(Screen::Overview);
    let screen = stack(screens, move |screen| match screen {
        Screen::Overview => overview(message, screens),
        Screen::Viewfinder => camera::viewfinder(message),
        Screen::Bill(document) => bill::bill(&document),
    });
    column().fill().child(screen).child(toast(message))
}

fn overview(message: Message, screens: Stack<Screen>) -> Element {
    page("Services")
        .gap(24.0)
        .child(notifications::section_with(message))
        .child(camera::section_with(message, screens))
        .child(codes::codes(message))
        .child(account::section_with(message))
        .child(owner::safe(message))
        .child(place::place(message))
        .children(system::sections(message))
        .child(pictures::pictures(message))
        .child(files::files(message, screens))
        .child(people::people(message))
        .child(transfers::away(message))
        .child(device::device())
        .child(sound::sound())
        .child(note::note(message))
        .child(sound::film())
        .into()
}

fn section(title: &'static str, rows: impl IntoIterator<Item = Element>) -> Element {
    column()
        .gap(8.0)
        .child(heading(title))
        .child(card().children(rows))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

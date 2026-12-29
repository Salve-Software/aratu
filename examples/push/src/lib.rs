//! A harbor whose server tells of the boats that come in: as notifications, and within the app while it is
//! open. `aratu push "Aurora is in" --link aratu-push://boats/Aurora` does what the server would.

#[cfg(test)]
mod tests;

use aratu::components::{Theme, caption, card, empty_state, heading, list_row, page, toast};
use aratu::notifications::{Permission, dismiss_all, permission, request_permission};
use aratu::push::{Message, on_message, token};
use aratu::system::{copy, open_settings};
use aratu::{
    Config, Element, Error, Signal, Stack, column, on_link, on_resume, show, signal, spawn, stack,
};
use support::Arguments;

const BOATS: &str = "aratu-push://boats/";

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let config = Config {
        title: "Aratu: push".into(),
        size: (420.0, 860.0),
        ..Theme::default().config()
    };
    options.run(config, harbor)
}

#[derive(Clone)]
enum Screen {
    Harbor,
    Boat(String),
}

type Screens = Stack<Screen>;

fn harbor() -> Element {
    let news = signal(Vec::<Message>::new());
    let told = signal(None::<String>);
    let screens = Stack::new(Screen::Harbor);
    on_link(move |link| open(link, screens));
    on_message(move |message| {
        news.update(|news| news.insert(0, message.clone()));
        true
    });
    on_resume(dismiss_all);
    let screen = stack(screens, move |screen| match screen {
        Screen::Harbor => overview(news, told, screens),
        Screen::Boat(boat) => boat_screen(boat),
    });
    column().fill().child(screen).child(toast(told))
}

fn open(link: &str, screens: Screens) {
    if let Some(boat) = link.strip_prefix(BOATS) {
        screens.push(Screen::Boat(boat.to_owned()));
    }
}

fn overview(news: Signal<Vec<Message>>, told: Signal<Option<String>>, screens: Screens) -> Element {
    let row = move |message: Signal<Message>| {
        let message = message.get_untracked();
        let link = message.link.unwrap_or_default();
        let row = list_row(message.title).subtitle(message.body);
        row.on_tap(move || open(&link, screens)).into()
    };
    let is_empty = move || news.with(Vec::is_empty);
    let came = card().each(news, |message| message.id.clone(), row);
    let nothing = || {
        let state = empty_state("No news yet");
        state
            .message("What comes while the app is open is here.")
            .into()
    };
    page("Harbor")
        .gap(24.0)
        .child(card().child(allow()).child(address(told)))
        .child(show(move || !is_empty(), || heading("News")))
        .child(came)
        .child(show(is_empty, nothing))
        .into()
}

fn allow() -> Element {
    let state = caption(|| match permission() {
        Permission::Undecided => "Ask".to_owned(),
        Permission::Granted => "Allowed".into(),
        Permission::Denied => "Open the settings".into(),
    });
    let ask = || match permission() {
        Permission::Undecided => {
            spawn(async {
                request_permission().await;
            });
        }
        Permission::Granted => {}
        Permission::Denied => open_settings(),
    };
    list_row("Show notifications")
        .trailing(state)
        .on_tap(ask)
        .into()
}

// An app gives it to its server, in an effect. Here it is copied, for a tool that sends to it.
fn address(told: Signal<Option<String>>) -> Element {
    let value = || token().map_or_else(|| "None yet".to_owned(), |token| token.value);
    let copy = move || {
        if let Some(token) = token() {
            copy(&token.value);
            told.set(Some("Copied".into()));
        }
    };
    list_row("Token").subtitle(value).on_tap(copy).into()
}

// Whoever looks at a boat is not told of it once more.
fn boat_screen(boat: String) -> Element {
    let own = format!("{BOATS}{boat}");
    on_message(move |message| message.link.as_ref() != Some(&own));
    page(boat)
        .child(caption("At berth 7, until the tide turns."))
        .into()
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

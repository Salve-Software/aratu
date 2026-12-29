//! A harbor whose server tells of the boats that come in: as notifications, and within the app while it is
//! open. `aratu push "Aurora is in" --link aratu-push://boats/Aurora` does what the server would, and
//! `aratu push --data tide=high` tells the app alone, which says so by itself also when it is closed.

#[cfg(test)]
mod tests;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aratu::components::{Theme, caption, card, empty_state, heading, list_row, page, toast};
use aratu::notifications::{Notification, Permission, dismiss_all, permission, request_permission};
use aratu::push::{Message, on_message, token};
use aratu::refresh::{Wake, on_refresh, refresh_every};
use aratu::system::{copy, open_settings};
use aratu::{
    Config, Element, Error, Signal, Stack, column, on_link, on_resume, show, signal, spawn, stack,
};
use support::Arguments;

const BOATS: &str = "aratu-push://boats/";
const TIDES: Duration = Duration::from_hours(6);
const FROM_HIGH_TO_HIGH: Duration = Duration::from_mins(12 * 60 + 25);

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    on_refresh(look_at_the_tide);
    let config = Config {
        title: "Aratu: push".into(),
        size: (420.0, 860.0),
        ..Theme::default().config()
    };
    options.run(config, harbor)
}

async fn look_at_the_tide(wake: Wake) {
    let tide = wake.data.get("tide").cloned();
    let tide = tide.unwrap_or_else(by_the_clock);
    let tide = Notification::new(format!("The tide is {tide}")).id("tide");
    tide.body("Look after your ropes.").show();
}

fn by_the_clock() -> String {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    let time = time.unwrap_or_default().as_secs() % FROM_HIGH_TO_HIGH.as_secs();
    let is_high = time < FROM_HIGH_TO_HIGH.as_secs() / 2;
    if is_high { "high" } else { "low" }.into()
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
        let message = with_title(message.clone());
        news.update(|news| {
            news.retain(|old| old.id != message.id);
            news.insert(0, message);
        });
        true
    });
    on_resume(dismiss_all);
    refresh_every(TIDES);
    let screen = stack(screens, move |screen| match screen {
        Screen::Harbor => overview(news, told, screens),
        Screen::Boat(boat) => boat_screen(boat),
    });
    column().fill().child(screen).child(toast(told))
}

fn with_title(mut message: Message) -> Message {
    if let Some(tide) = message.data.get("tide") {
        message.title = format!("The tide is {tide}");
    }
    message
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

use std::collections::BTreeMap;

use aratu::notifications::notified;
use aratu::push::{Service, Token, receive, set_token};
use aratu::refresh::{refreshes_every, wake};
use aratu::system::answer_requests_with;
use aratu::{AppState, Headless};

use super::*;

fn open_harbor() -> Headless {
    answer_requests_with(Permission::Granted);
    let mut app = Headless::launch(|| run(Arguments::from_script(None)));
    app.tap("Show notifications");
    app.settle();
    app
}

fn arrival(boat: &str) -> Message {
    Message {
        id: boat.into(),
        title: format!("{boat} is in"),
        body: "At berth 7".into(),
        link: Some(format!("{BOATS}{boat}")),
        ..Message::default()
    }
}

fn titles() -> Vec<String> {
    notified().into_iter().map(|one| one.title).collect()
}

#[test]
fn what_comes_while_the_app_is_open_is_in_it_and_is_shown() {
    let mut app = open_harbor();
    assert!(app.find("No news yet").is_some());
    receive(arrival("Aurora"));
    app.settle();
    assert_eq!(titles(), ["Aurora is in"]);
    app.tap("Aurora is in");
    app.settle();
    assert!(app.find("At berth 7, until the tide turns.").is_some());
}

#[test]
fn a_tap_opens_the_boat_and_whoever_looks_at_it_is_not_told_again() {
    let mut app = open_harbor();
    Headless::open_link("aratu-push://boats/Aurora");
    app.settle();
    receive(arrival("Aurora"));
    receive(arrival("Boreas"));
    app.settle();
    assert_eq!(titles(), ["Boreas is in"]);
    app.go_back();
    app.settle();
    receive(arrival("Aurora"));
    assert_eq!(titles(), ["Boreas is in", "Aurora is in"]);
    assert!(app.find("News").is_some());
}

#[test]
fn a_closed_app_tells_of_the_tide() {
    let mut app = open_harbor();
    assert_eq!(refreshes_every(), Some(TIDES));
    let run = || run(Arguments::from_script(None));
    wake(&mut app, run, [("tide", "high")]);
    assert_eq!(titles(), ["The tide is high"]);
    wake(&mut app, run, []);
    assert!(titles()[0].starts_with("The tide is "), "by the clock");
    app.relaunch(run);
    assert!(app.find("No news yet").is_some());
}

#[test]
fn what_is_for_the_app_alone_is_news_only_while_somebody_looks() {
    let mut app = open_harbor();
    let data = BTreeMap::from([("tide".into(), "high".into())]);
    let tide = Message {
        data,
        ..Message::default()
    };
    receive(tide.clone());
    receive(tide.clone());
    app.settle();
    let read = app.read();
    let told = read.iter().filter(|text| *text == "The tide is high");
    assert_eq!(told.count(), 1, "{read:?}");
    assert!(titles().is_empty());
    app.set_app_state(AppState::Hidden);
    receive(tide);
    app.settle();
    assert_eq!(titles(), ["The tide is high"]);
}

#[test]
fn the_token_is_there_once_the_system_told_it() {
    let mut app = open_harbor();
    assert!(app.find("None yet").is_some());
    set_token(Some(Token {
        service: Service::Firebase,
        value: "cUxNq2".into(),
    }));
    app.settle();
    app.tap("Token");
    app.settle();
    assert!(app.find("Copied").is_some());
}

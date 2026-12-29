use aratu::Headless;
use aratu::notifications::notified;
use aratu::push::{Service, Token, receive, set_token};
use aratu::system::answer_requests_with;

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

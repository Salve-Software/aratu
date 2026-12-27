use aratu::auth::sign_in_with;
use aratu::system::{Permission, answer_requests_with, opened};
use aratu::{AppState, Error, Headless};
use support::Arguments;

use super::run;

fn start() -> Result<(), Error> {
    run(Arguments::from_script(None))
}

fn open() -> Headless {
    let mut app = Headless::launch(start);
    app.set_size(390.0, 1600.0);
    app
}

fn is_on(app: &Headless) -> bool {
    let mut states = app.elements().into_iter().map(|element| element.state);
    let checked = states.find_map(|state| state.checked);
    checked.expect("the switch")
}

#[test]
fn the_choice_is_there_when_the_app_opens_again() {
    let mut app = open();
    assert!(!is_on(&app));
    let [x, y, ..] = app.find("A choice").expect("its row").frame;
    app.tap_at(340.0, y + 5.0);
    assert!(is_on(&app), "tapped at the right of {x}, {y}");

    app.relaunch(start);
    assert!(is_on(&app));
    assert!(app.find("Opened 2 times").is_some());
}

#[test]
fn copying_shows_a_message() {
    let mut app = open();
    app.tap("Copy a text");
    app.settle();
    assert!(app.find("Copied").is_some());
}

#[test]
fn an_address_that_no_app_takes_is_told() {
    let mut app = open();
    app.tap("Call a boat");
    app.settle();
    assert!(app.find("No app opened it").is_some());
}

fn count(app: &Headless, text: &str) -> usize {
    app.read()
        .iter()
        .filter(|read| read.ends_with(text))
        .count()
}

#[test]
fn a_permission_is_asked_for_once_and_then_only_the_settings_change_it() {
    let mut app = open();
    assert_eq!(count(&app, "Ask"), 2, "for notifications and the camera");

    answer_requests_with(Permission::Granted);
    app.tap("Show notifications");
    app.settle();
    assert_eq!([count(&app, "Ask"), count(&app, "Allowed")], [1, 1]);

    answer_requests_with(Permission::Denied);
    app.tap("Use the camera");
    app.settle();
    assert_eq!(count(&app, "Open the settings"), 1);
}

#[test]
fn the_viewfinder_opens_only_with_the_permission() {
    let mut app = open();
    app.tap("Open the viewfinder");
    app.settle();
    assert!(app.find("The camera is not allowed").is_some());

    answer_requests_with(Permission::Granted);
    app.tap("Use the camera");
    assert_eq!(opened(), ["app-settings:"]);
    app.set_app_state(AppState::Hidden);
    app.set_app_state(AppState::Active);
    app.tap("Open the viewfinder");
    app.settle();
    assert!(app.find("Flip").is_some());
}

#[test]
fn the_user_of_the_link_is_signed_in_until_they_sign_out() {
    let mut app = open();
    app.tap("Sign in");
    app.settle();
    assert!(app.find("Not signed in").is_some());

    sign_in_with(|page| {
        let is_local = page.starts_with("http://127.0.0.1:");
        is_local.then(|| "aratu-services://signed-in?user=Ana".to_owned())
    });
    app.tap("Sign in");
    app.settle();
    app.tap("Sign out, Ana");
    app.settle();
    assert!(app.find("Sign out").is_none());
}

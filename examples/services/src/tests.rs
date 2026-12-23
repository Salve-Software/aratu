use aratu::Headless;

use super::app;

fn open() -> Headless {
    Headless::new(390.0, 1600.0, 2.0, app)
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

    drop(app);
    let app = open();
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

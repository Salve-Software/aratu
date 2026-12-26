use super::{in_light_and_dark, open, save};
use crate::samples::trip::sample;

#[test]
fn what_was_chosen_is_on_the_screen_that_asked() {
    let mut app = open("Trip");
    for (end, harbor) in [("From", "Santos"), ("To", "Paraty")] {
        app.tap(end);
        app.settle();
        app.tap(harbor);
        app.settle();
    }
    let shown = app.read().join(", ");
    assert!(
        shown.contains("From, Santos") && shown.contains("To, Paraty"),
        "{shown}"
    );
    app.tap("From");
    app.settle();
    let chosen = app.find("Santos").expect("the harbor");
    assert!(chosen.state.selected);
}

#[test]
fn going_back_chooses_nothing() {
    let mut app = open("Trip");
    app.tap("From");
    app.settle();
    app.tap("Back");
    app.settle();
    assert!(app.find("Choose a harbor").is_some());
}

#[test]
fn an_app_that_the_system_ended_goes_on_in_the_same_place() {
    let mut app = open("Trip");
    app.tap("From");
    app.settle();
    app.restart(sample);
    app.tap("Ubatuba");
    app.settle();
    assert!(app.find("Ubatuba").is_some() && app.find("A trip").is_some());
}

#[test]
fn pictures() {
    in_light_and_dark("Trip", |app, look| {
        app.tap("From");
        app.settle();
        app.tap("Santos");
        app.settle();
        save(app, &format!("trip-{look}"));
        app.tap("From");
        app.settle();
        save(app, &format!("trip-choosing-{look}"));
    });
}

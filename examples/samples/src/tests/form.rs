use aratu::Role;

use super::{in_light_and_dark, open, save};

const NO_TITLE: &str = "Every book has a title";
const NO_NUMBER: &str = "A number above zero";

#[test]
fn nothing_is_wrong_before_anything_was_done() {
    let app = open("Form");
    assert!(app.find(NO_TITLE).is_none() && app.find(NO_NUMBER).is_none());
}

#[test]
fn a_field_that_was_left_says_what_is_wrong_with_it() {
    let mut app = open("Form");
    app.tap("Title");
    app.tap("Pages");
    app.type_text("0");
    assert!(app.find(NO_NUMBER).is_none(), "it is still written in");
    app.tap("Title");
    assert!(app.find(NO_NUMBER).is_some());
    assert!(
        app.find(NO_TITLE).is_none(),
        "nothing was written there yet"
    );
    app.tap("Pages");
    app.type_text("12");
    assert!(app.find(NO_NUMBER).is_none(), "as soon as it is right");
}

#[test]
fn what_is_wrong_is_not_saved_but_written_again() {
    let mut app = open("Form");
    app.tap("Save");
    app.settle();
    assert!(app.find(NO_TITLE).is_some() && app.find(NO_NUMBER).is_some());
    assert!(app.is_keyboard_shown());
    app.type_text("Dune");
    app.tap("Save");
    app.settle();
    assert!(app.find("Dune is saved").is_none());
    app.type_text("612");
    app.tap("Save");
    app.advance(0.5);
    assert!(app.find("Dune is saved").is_some());
    assert!(!app.is_keyboard_shown());
}

#[test]
fn a_reader_finds_the_link_in_the_text() {
    let app = open("Form");
    assert_eq!(
        app.find("the rules").map(|link| link.role),
        Some(Role::Link)
    );
}

#[test]
fn pictures() {
    in_light_and_dark("Form", |app, look| {
        app.tap("Save");
        app.settle();
        save(app, &format!("form-{look}"));
        app.type_text("Dune");
        app.tap("Pages");
        app.type_text("612");
        app.tap("Save");
        app.advance(0.6);
        save(app, &format!("form-saved-{look}"));
    });
}

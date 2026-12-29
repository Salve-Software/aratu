use aratu::prelude::*;

use super::{in_light_and_dark, open, save};

const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: false,
};

fn shown(app: &Headless) -> String {
    app.find("Phone").expect("the field").value
}

fn type_digits(app: &mut Headless, digits: &str) {
    for digit in digits.chars() {
        app.type_text(&digit.to_string());
    }
}

#[test]
fn digits_go_into_groups_as_they_are_typed() {
    let mut app = open("Phone number");
    app.tap("Phone");
    let groups = ["1", "1", "9", "8765", "4", "321"].map(|digits| {
        type_digits(&mut app, digits);
        shown(&app)
    });
    let wanted = [
        "(1",
        "(11",
        "(11) 9",
        "(11) 98765",
        "(11) 98765-4",
        "(11) 98765-4321",
    ];
    assert_eq!(groups, wanted);
    app.tap("Save");
    assert_eq!(app.announced(), ["(11) 98765-4321 is saved"]);
}

#[test]
fn the_caret_stays_behind_its_digit() {
    let mut app = open("Phone number");
    app.tap("Phone");
    type_digits(&mut app, "1198765432");
    for _ in 0.."8765-432".len() {
        app.press_key(Key::Left, NONE);
    }
    app.press_key(Key::Backspace, NONE);
    assert_eq!(shown(&app), "(11) 87654-32");
    type_digits(&mut app, "20");
    assert_eq!(shown(&app), "(11) 20876-5432");
}

#[test]
fn the_phone_fills_in_its_own_number() {
    let mut app = open("Phone number");
    app.tap("Phone");
    for (number, wanted) in [("+11 98765 4321", "(11) 98765-4321"), ("119", "(11) 9")] {
        app.autofill(&[(Autofill::Phone, number)]);
        assert_eq!(shown(&app), wanted);
    }
    type_digits(&mut app, "8");
    assert_eq!(shown(&app), "(11) 98", "the caret is at its end");
}

#[test]
fn a_number_looks_as_one_in_light_and_dark() {
    in_light_and_dark("Phone number", |app, look| {
        app.tap("Phone");
        type_digits(app, "11987654321");
        save(app, &format!("phone number {look}"));
    });
}

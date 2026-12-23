use aratu::{Element, Headless, signal};

use super::app;

fn open() -> Headless {
    Headless::new(390.0, 844.0, 2.0, app)
}

#[test]
fn saving_shows_a_message_when_it_is_done() {
    let mut app = open();
    app.tap("Save");
    app.advance(2.0);
    assert_eq!(app.read().last().map(String::as_str), Some("Saved"));
}

#[test]
fn an_account_needs_every_field() {
    let mut app = open();
    app.tap("Form");
    app.settle();
    let is_disabled = |app: &Headless| {
        let create = app.find("Create account").expect("the button");
        create.state.disabled
    };
    for (field, text) in [
        ("Name", "Ana"),
        ("Email", "ana@example"),
        ("Password", "crabs"),
    ] {
        app.tap(field);
        app.type_text(text);
    }
    app.tap("I accept the terms");
    assert!(is_disabled(&app));
    assert!(app.find("At least 8 characters").is_some());

    app.tap("Email");
    app.type_text(".com");
    app.tap("Password");
    app.type_text("abc");
    app.settle();
    assert!(!is_disabled(&app));
    app.tap("Create account");
    app.advance(1.0);
    assert!(app.find("Welcome, Ana").is_some());
}

#[test]
fn a_date_and_a_time_are_chosen_in_sheets() {
    let mut app = Headless::new(390.0, 1400.0, 2.0, app);
    app.tap("Date, None");
    app.settle();
    app.tap("20 January 2026");
    app.tap("Done");
    app.settle();
    assert!(app.find("Date, 20 January 2026").is_some());

    app.tap("Time, 09:30");
    app.settle();
    let [x, y, w, h] = app.find("Hour").expect("a wheel").frame;
    app.tap_at(x + w / 2.0, y + h / 2.0 - 38.0);
    app.settle();
    app.tap("Done");
    app.settle();
    assert!(app.find("Time, 08:30").is_some());
}

#[test]
fn every_tab_fits_a_small_screen() {
    let _ = signal(());
    for tab in ["Controls", "Form", "Settings"] {
        let mut app = Headless::new(320.0, 568.0, 2.0, app as fn() -> Element);
        app.tap(tab);
        app.settle();
        for element in app.elements() {
            let [x, _, width, _] = element.frame;
            assert!(x >= 0.0 && x + width <= 320.5, "{tab}: {}", element.label);
        }
    }
}

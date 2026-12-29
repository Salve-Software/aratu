use std::cell::Cell;
use std::rc::Rc;

use aratu::AppState;
use aratu::biometrics::{Error, Method, authenticate_with, set_method};

use super::{in_light_and_dark, open, save};

#[test]
fn it_opens_for_its_owner_and_closes_when_they_leave() {
    let is_owner = Rc::new(Cell::new(true));
    let who = Rc::clone(&is_owner);
    authenticate_with(move |_| who.get().then_some(()).ok_or(Error::Canceled));
    let mut app = open("Diary");
    app.settle();
    app.tap("Today");
    app.type_text("Low tide at six");
    app.set_app_state(AppState::Inactive);
    app.set_app_state(AppState::Active);
    assert!(app.find("Today").is_some(), "{:?}", app.read());

    is_owner.set(false);
    app.set_app_state(AppState::Hidden);
    assert!(app.find("Today").is_none(), "{:?}", app.read());
    app.set_app_state(AppState::Active);
    app.settle();
    assert!(app.find("Your diary is closed").is_some());
    is_owner.set(true);
    app.tap("Open");
    app.settle();
    let words = app.find("Today").expect("the diary").value;
    assert_eq!(words, "Low tide at six");
}

#[test]
fn a_phone_without_a_code_is_told_to_get_one() {
    set_method(Method::Nothing);
    let mut app = open("Diary");
    app.settle();
    let told = app.read().join(" ");
    assert!(told.contains("This phone has no code"), "{told}");
}

#[test]
fn pictures() {
    in_light_and_dark("Diary", |app, look| {
        app.settle();
        save(app, &format!("diary-closed-{look}"));
        authenticate_with(|_| Ok(()));
        app.tap("Open");
        app.settle();
        save(app, &format!("diary-{look}"));
        authenticate_with(|_| Err(Error::Canceled));
    });
}

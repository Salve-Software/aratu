use aratu::net::{Response, respond_with};
use aratu::prelude::*;
use aratu::system::copy;

use super::{in_light_and_dark, open, save};

const EMAIL: &str = "ana@example.com";
const PASSWORD: &str = "low-tide-29";
const KNOWN: [(Autofill, &str); 2] = [(Autofill::Username, EMAIL), (Autofill::Password, PASSWORD)];

pub(super) fn answer_with(status: u16) {
    respond_with(move |request| {
        assert_eq!(request.url, "https://harbor.example/account");
        Ok(Response {
            status,
            ..Response::default()
        })
    });
}

#[test]
fn the_phone_fills_in_the_account_and_the_code() {
    answer_with(200);
    let mut app = open("Sign in");
    app.tap("Email");
    app.autofill(&KNOWN);
    app.tap("Sign in");
    app.settle();
    app.tap("The code in the message");
    app.autofill(&[(Autofill::OneTimeCode, "314159")]);
    app.tap("Go on");
    app.settle();
    assert!(app.find("The tide turns at six.").is_some());
    assert!(!app.is_keyboard_shown());
}

#[test]
fn a_code_from_a_mail_is_pasted() {
    answer_with(200);
    let mut app = open("Sign in");
    app.tap("Sign in");
    app.settle();
    copy("271828\n");
    app.tap("Paste");
    let code = app.find("The code in the message").expect("the field");
    assert_eq!(code.value, "271828");
}

#[test]
fn a_password_that_was_taken_is_offered_to_save_and_a_wrong_one_is_not() {
    answer_with(401);
    let mut app = open("Sign in");
    app.tap("Email");
    app.type_text(EMAIL);
    app.tap("Password");
    app.type_text(PASSWORD);
    app.tap("Sign in");
    app.settle();
    assert!(app.find("the server answered with error 401").is_some());
    assert_eq!(app.offered_password(), None);
    answer_with(200);
    app.tap("Sign in");
    app.settle();
    let saved = Some((EMAIL.to_owned(), PASSWORD.to_owned()));
    assert_eq!(app.offered_password(), saved);
}

#[test]
fn a_new_password_is_told_as_one() {
    answer_with(200);
    let mut app = open("Sign in");
    app.tap("I am new here");
    app.settle();
    app.tap("New password");
    app.autofill(&[
        (Autofill::Username, EMAIL),
        (Autofill::NewPassword, "x7-Moon-31"),
    ]);
    app.tap("Sign up");
    app.settle();
    let saved = Some((EMAIL.to_owned(), "x7-Moon-31".to_owned()));
    assert_eq!(app.offered_password(), saved);
}

#[test]
fn pictures() {
    answer_with(200);
    in_light_and_dark("Sign in", |app, look| {
        app.tap("Email");
        app.autofill(&KNOWN);
        save(app, &format!("sign-in-{look}"));
        app.tap("Sign in");
        app.settle();
        save(app, &format!("sign-in-code-{look}"));
    });
}

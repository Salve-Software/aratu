//! What is not on a tape, and what is told apart on it.

use super::*;
use crate::Config;
use crate::host::text_input::{has_secure_field, read_clipboard};

const PASSWORD: &str = "maré-alta-42";

fn holds(tape: &[u8], text: &str) -> bool {
    tape.windows(text.len()).any(|part| part == text.as_bytes())
}

fn sign_in() -> Result<(), Error> {
    run(Config::default(), || {
        let (name, password) = (signal(String::new()), signal(String::new()));
        let count = move || format!("{} letters", password.with(|it| it.chars().count()));
        column()
            .child(text_input(name).placeholder("Name").height(40.0))
            .child(
                text_input(password)
                    .placeholder("Password")
                    .secure()
                    .height(40.0),
            )
            .child(text(count))
    })
}

#[test]
fn what_is_written_in_a_secure_field_is_not_on_the_tape() {
    let tape = used(
        sign_in,
        tap(40, 30.0, 20.0)
            .into_iter()
            .chain([letters(80, "Ana")])
            .chain(tap(120, 30.0, 60.0))
            .chain([letters(160, PASSWORD)]),
        300,
    );
    assert!(holds(&tape, "Ana"));
    assert!(!holds(&tape, PASSWORD) && !holds(&tape, "alta"));
    let replay = played(&tape, sign_in);
    assert!(replay.find("12 letters").is_some(), "{:?}", replay.read());
    assert_eq!(replay.difference(), None);
}

#[test]
fn a_password_that_the_phone_fills_in_is_not_on_the_tape() {
    let fill = |at, field, text: &str| {
        let text = text.into();
        (Duration::from_millis(at), Input::Fill { field, text })
    };
    let filled = [
        fill(80, 1, "Ana"),
        fill(90, 2, PASSWORD),
        fill(100, 9, "marinha"),
    ];
    let tape = used(sign_in, tap(40, 30.0, 60.0).into_iter().chain(filled), 300);
    assert!(holds(&tape, "Ana"));
    assert!(!holds(&tape, PASSWORD) && !holds(&tape, "alta"));
    assert!(
        !holds(&tape, "marinha"),
        "nor what is for a field that has left"
    );
    let replay = played(&tape, sign_in);
    assert_eq!(replay.find("Name").expect("the field").value, "Ana");
    assert!(replay.find("12 letters").is_some(), "{:?}", replay.read());
    assert_eq!(replay.difference(), None);
}

#[test]
fn what_is_pasted_where_a_password_is_asked_for_is_not_on_the_tape() {
    let app = || {
        run(Config::default(), || {
            let password = signal(String::new());
            let copied = || read_clipboard(|| Some(PASSWORD.into()), has_secure_field);
            let paste = move || password.set(copied().unwrap_or_default());
            let count = move || format!("{} letters", password.with(|it| it.chars().count()));
            column()
                .child(text("Paste").height(40.0).on_tap(paste))
                .child(text_input(password).secure().height(40.0))
                .child(text(count))
        })
    };
    let tape = used(app, tap(40, 30.0, 20.0), 300);
    assert!(!holds(&tape, PASSWORD) && !holds(&tape, "alta"));
    let replay = played(&tape, app);
    assert!(replay.find("12 letters").is_some(), "{:?}", replay.read());
}

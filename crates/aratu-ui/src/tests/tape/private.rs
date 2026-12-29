//! What is not on a tape, and what is told apart on it.

use super::*;
use crate::Config;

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

//! The button over the keyboards of an iPhone that have no return key.

use aratu_shell::{Keyboard, ReturnKey};

use crate::host::text_input;
use crate::system::do_as_on;
use crate::{Element, Headless, column, signal, text_input};

fn field(keyboard: Keyboard) -> Element {
    text_input(signal(String::new())).keyboard(keyboard)
}

fn button_on(system: &str, fields: impl IntoIterator<Item = Element>) -> Option<&'static str> {
    do_as_on(Some(system), None);
    let fields: Vec<_> = fields.into_iter().map(|field| field.height(40.0)).collect();
    let mut app = Headless::new(300.0, 600.0, 1.0, move || column().fill().children(fields));
    app.tap_at(100.0, 20.0);
    let button = text_input::text_input().expect("a focused field").button;
    do_as_on(None, None);
    button
}

#[test]
fn a_pad_has_the_word_of_the_return_key_over_it() {
    for keyboard in [Keyboard::Number, Keyboard::Decimal, Keyboard::Phone] {
        assert_eq!(button_on("ios", [field(keyboard)]), Some("Done"));
        let two = [field(keyboard), field(Keyboard::Text)];
        assert_eq!(button_on("ios", two), Some("Next"));
    }
    let code = || field(Keyboard::Number);
    let submits = code().on_submit(|_: &str| {});
    assert_eq!(button_on("ios", [submits]), Some("Done"));
    for (key, word) in [
        (ReturnKey::Go, "Go"),
        (ReturnKey::Search, "Search"),
        (ReturnKey::Send, "Send"),
    ] {
        assert_eq!(button_on("ios", [code().return_key(key)]), Some(word));
    }
}

#[test]
fn a_keyboard_with_a_return_key_has_no_button_over_it() {
    for keyboard in [Keyboard::Text, Keyboard::SignedNumber, Keyboard::Email] {
        assert_eq!(button_on("ios", [field(keyboard)]), None, "{keyboard:?}");
    }
    let number = field(Keyboard::Number);
    assert_eq!(button_on("android", [number]), None, "it has the key");
}

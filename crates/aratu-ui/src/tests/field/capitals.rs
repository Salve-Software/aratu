//! The letters that the keyboard of a field starts in capitals.

use aratu_scene::Scene;
use aratu_shell::{Capitalize, Keyboard};

use crate::host::text_input;
use crate::{Element, mount, signal, text_area, text_input};

fn capitals_of(field: Element) -> Capitalize {
    let mut scene = Scene::new();
    let field = field.focused(signal(true));
    mount(&mut scene, field, 400.0, 200.0, 1.0);
    let input = text_input::text_input().expect("a focused field");
    input.capitalize
}

fn field() -> Element {
    text_input(signal(String::new()))
}

#[test]
fn plain_text_starts_its_sentences_in_capitals() {
    assert_eq!(capitals_of(field()), Capitalize::Sentences);
    let area = text_area(signal(String::new()));
    assert_eq!(capitals_of(area), Capitalize::Sentences);
}

#[test]
fn what_is_not_plain_text_has_no_capitals() {
    for keyboard in [
        Keyboard::Number,
        Keyboard::Decimal,
        Keyboard::SignedNumber,
        Keyboard::Phone,
        Keyboard::Email,
        Keyboard::Url,
    ] {
        let capitals = capitals_of(field().keyboard(keyboard));
        assert_eq!(capitals, Capitalize::Never, "{keyboard:?}");
    }
    assert_eq!(capitals_of(field().secure()), Capitalize::Never);
}

#[test]
fn a_field_has_the_capitals_that_the_app_sets() {
    for capitals in [
        Capitalize::Never,
        Capitalize::Words,
        Capitalize::Sentences,
        Capitalize::Characters,
    ] {
        assert_eq!(capitals_of(field().capitalize(capitals)), capitals);
        let address = field().capitalize(capitals).keyboard(Keyboard::Url);
        assert_eq!(capitals_of(address), capitals, "of an address");
        let password = field().capitalize(capitals).secure();
        assert_eq!(capitals_of(password), capitals, "of a password");
    }
}

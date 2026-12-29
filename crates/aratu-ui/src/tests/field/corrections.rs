//! Whether the system corrects what is typed in a field.

use aratu_scene::Scene;
use aratu_shell::Keyboard;

use crate::host::text_input;
use crate::{Element, mount, signal, text_area, text_input};

const NOT_PLAIN: [Keyboard; 6] = [
    Keyboard::Number,
    Keyboard::Decimal,
    Keyboard::SignedNumber,
    Keyboard::Phone,
    Keyboard::Email,
    Keyboard::Url,
];

fn is_corrected(field: Element) -> bool {
    let mut scene = Scene::new();
    let field = field.focused(signal(true));
    mount(&mut scene, field, 400.0, 200.0, 1.0);
    let input = text_input::text_input().expect("a focused field");
    input.autocorrect
}

fn field() -> Element {
    text_input(signal(String::new()))
}

#[test]
fn plain_text_is_corrected() {
    assert!(is_corrected(field()));
    assert!(is_corrected(text_area(signal(String::new()))));
}

#[test]
fn what_is_not_plain_text_is_not_corrected() {
    for keyboard in NOT_PLAIN {
        assert!(!is_corrected(field().keyboard(keyboard)), "{keyboard:?}");
    }
}

#[test]
fn a_field_is_corrected_as_the_app_sets() {
    assert!(!is_corrected(field().autocorrect(false)));
    for keyboard in NOT_PLAIN {
        let corrected = field().keyboard(keyboard).autocorrect(true);
        assert!(is_corrected(corrected), "{keyboard:?}");
    }
}

#[test]
fn a_password_is_never_corrected() {
    assert!(!is_corrected(field().secure()));
    assert!(!is_corrected(field().secure().autocorrect(true)));
}

use aratu_scene::{Rgba, Scene};
use aratu_shell::{Key, Modifiers};

use super::{INK, glyphs, marks, press, pressed};
use crate::host::{access, text_input};
use crate::{Element, Signal, column, mount, signal, text_input};

fn password(value: Signal<String>) -> Element {
    column().fill().padding(20.0).child(
        text_input(value)
            .secure()
            .font_size(16.0)
            .color(INK)
            .padding(8.0)
            .width(200.0)
            .background(Rgba::WHITE),
    )
}

#[test]
fn a_secure_field_shows_a_mark_per_character() {
    let mut scene = Scene::new();
    let value = signal(String::from("s\u{e3}o"));
    mount(&mut scene, password(value), 400.0, 200.0, 1.0);

    let shown = glyphs(&scene);

    assert_eq!(shown.len(), 3);
    assert!(shown.windows(2).all(|pair| pair[0].0.w == pair[1].0.w));
}

#[test]
fn a_secure_field_edits_the_character_under_its_mark() {
    let mut scene = Scene::new();
    let value = signal(String::from("cr\u{e1}b"));
    mount(&mut scene, password(value), 400.0, 200.0, 1.0);
    let shown = glyphs(&scene);
    let between = (shown[2].0.x + shown[2].0.w + shown[3].0.x) / 2.0;

    press(&mut scene, between, 35.0);
    pressed(&mut scene, Key::Backspace);

    assert_eq!(value.get(), "crb");
    assert_eq!(glyphs(&scene).len(), 3);
    let (caret, _) = marks(&scene);
    assert!(caret.x > shown[1].0.x && caret.x < shown[2].0.x + shown[2].0.w);
}

#[test]
fn two_taps_select_a_whole_password_and_tell_no_word_of_it() {
    let mut scene = Scene::new();
    let value = signal(String::from("low tide, late"));
    mount(&mut scene, password(value), 400.0, 200.0, 1.0);
    for _ in 0..2 {
        press(&mut scene, 40.0, 35.0);
    }
    let state = text_input::text_input().expect("a focused field").state;
    assert_eq!((state.anchor, state.cursor), (0, value.get().len()));
}

#[test]
fn a_secure_field_is_neither_copied_nor_read_out() {
    let mut scene = Scene::new();
    let value = signal(String::from("abc"));
    mount(&mut scene, password(value), 400.0, 200.0, 1.0);
    press(&mut scene, 100.0, 35.0);
    let command = Modifiers {
        command: true,
        ..Modifiers::default()
    };

    text_input::key(Key::Character('a'), command);
    text_input::key(Key::Character('x'), command);

    assert_eq!(value.get(), "abc", "cutting takes nothing");
    let read = access::elements();
    assert_eq!(read[0].value, "\u{2022}\u{2022}\u{2022}");
    let input = text_input::text_input().expect("a focused field");
    assert!(input.secure);
    assert_eq!(
        input.state.text, "abc",
        "the platform's field holds the text"
    );
}

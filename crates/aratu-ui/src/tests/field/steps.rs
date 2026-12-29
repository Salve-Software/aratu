//! What a key takes back in a plain field.

use aratu_shell::{Key, Modifiers};

use crate::{Element, Headless, Signal, column, set_test_clipboard, signal, text_area, text_input};

const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: false,
};
const COMMAND: Modifiers = Modifiers {
    command: true,
    ..NONE
};
const BACK: (Key, Modifiers) = (Key::Character('z'), COMMAND);
const ON: (Key, Modifiers) = (
    Key::Character('z'),
    Modifiers {
        shift: true,
        ..COMMAND
    },
);

fn open(field: impl FnOnce() -> Element + 'static) -> Headless {
    let label = |field: Element| field.accessibility_label("Note");
    let mut app = Headless::new(300.0, 300.0, 1.0, move || column().child(label(field())));
    app.tap("Note");
    app
}

fn press(app: &mut Headless, (key, modifiers): (Key, Modifiers)) {
    app.press_key(key, modifiers);
}

fn type_letters(app: &mut Headless, text: &str) {
    for letter in text.chars() {
        app.type_text(&letter.to_string());
    }
}

#[test]
fn words_are_taken_back_one_by_one_and_come_again() {
    let text = signal(String::new());
    let mut app = open(move || text_input(text));
    type_letters(&mut app, "low tide at");
    let mut seen = Vec::new();
    for key in [BACK, BACK, BACK, BACK, ON, ON] {
        press(&mut app, key);
        seen.push(text.get_untracked());
    }
    assert_eq!(seen, ["low tide ", "low ", "", "", "low ", "low tide "]);
    type_letters(&mut app, "is");
    press(&mut app, ON);
    assert_eq!(text.get_untracked(), "low tide is", "there is no other way");
    press(&mut app, (Key::Character('y'), COMMAND));
    press(&mut app, BACK);
    assert_eq!(text.get_untracked(), "low tide ");
}

#[test]
fn what_was_selected_is_selected_again() {
    let text = signal("Tide at six".to_owned());
    let mut app = open(move || text_area(text));
    press(&mut app, (Key::Character('a'), COMMAND));
    type_letters(&mut app, "No");
    assert_eq!(text.get_untracked(), "No");
    press(&mut app, BACK);
    assert_eq!(text.get_untracked(), "Tide at six");
    assert_eq!(app.selected().as_deref(), Some("Tide at six"));
    press(&mut app, (Key::Right, NONE));
    for _ in 0..3 {
        press(&mut app, (Key::Backspace, NONE));
    }
    set_test_clipboard("noon", None);
    press(&mut app, (Key::Character('v'), COMMAND));
    assert_eq!(text.get_untracked(), "Tide at noon");
    press(&mut app, BACK);
    assert_eq!(text.get_untracked(), "Tide at ");
    press(&mut app, BACK);
    assert_eq!(text.get_untracked(), "Tide at six");
    app.type_text("!");
    assert_eq!(text.get_untracked(), "Tide at six!", "the caret is there");
}

#[test]
fn a_word_that_the_keyboard_corrected_comes_back() {
    let text = signal(String::new());
    let mut app = open(move || text_input(text));
    type_letters(&mut app, "a teh");
    app.correct(2..5, "the");
    assert_eq!(text.get_untracked(), "a the");
    press(&mut app, BACK);
    assert_eq!(text.get_untracked(), "a teh");
}

#[test]
fn a_text_of_the_app_and_a_password_have_no_steps() {
    let text = signal(String::new());
    let mut app = open(move || text_input(text));
    type_letters(&mut app, "low");
    text.set("High".to_owned());
    app.settle();
    press(&mut app, BACK);
    assert_eq!(text.get_untracked(), "High");
    let word = signal(String::new());
    let mut app = open(move || text_input(word).secure());
    type_letters(&mut app, "tide");
    press(&mut app, BACK);
    assert_eq!(word.get_untracked(), "tide");
}

fn change(app: &mut Headless, text: Signal<String>, mut any: impl FnMut(usize) -> usize) {
    let shift = Modifiers {
        shift: true,
        ..NONE
    };
    let word = Modifiers { alt: true, ..NONE };
    let held = [NONE, NONE, word, COMMAND][any(4)];
    match any(9) {
        0..=2 => app.type_text([" ", "a", "é", "👍🏽", "\n", "two words"][any(6)]),
        3 => press(app, (Key::Backspace, held)),
        4 => press(app, (Key::Delete, held)),
        5 => press(app, ([Key::Left, Key::Right][any(2)], NONE)),
        6 => press(app, ([Key::Left, Key::Right, Key::Home][any(3)], shift)),
        7 => press(app, (Key::Character(['x', 'v', 'z'][any(3)]), COMMAND)),
        _ => {
            let text = text.get_untracked();
            let mut ends = [0; 2].map(|_| text.floor_char_boundary(any(text.len() + 1)));
            ends.sort_unstable();
            app.correct(ends[0]..ends[1], ["", "is", "no "][any(3)]);
        }
    }
}

#[test]
fn every_step_goes_back_to_the_first_text_and_on_to_the_last() {
    const FIRST: &str = "Tide at six";
    let mut seed = 0x2f6e_u64;
    let mut any = move |end: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize % end
    };
    for round in 0..300 {
        let text = signal(FIRST.to_owned());
        let mut app = open(move || text_area(text));
        for _ in 0..40 {
            change(&mut app, text, &mut any);
        }
        app.type_text("!");
        let last = text.get_untracked();
        for (key, wanted) in [(BACK, FIRST), (ON, last.as_str())] {
            for _ in 0..42 {
                press(&mut app, key);
            }
            let is = text.get_untracked();
            assert_eq!(is, wanted, "round {round}, {key:?}");
        }
    }
}

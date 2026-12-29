//! A phone number that is put in groups as it is typed. The caret stays behind the digit that it was behind.

use aratu::prelude::*;

const MASK: &str = "(##) #####-####";

fn digits_in(text: &str) -> impl Iterator<Item = char> {
    text.chars().filter(char::is_ascii_digit)
}

fn masked(text: &str) -> String {
    let (mut digits, mut masked) = (digits_in(text).peekable(), String::new());
    for sign in MASK.chars() {
        if digits.peek().is_none() {
            break;
        }
        masked.extend(if sign == '#' {
            digits.next()
        } else {
            Some(sign)
        });
    }
    masked
}

fn moved_caret(caret: usize, typed: &str, shown: &str) -> usize {
    let before = digits_in(typed.get(..caret).unwrap_or(typed)).count();
    let digits = shown
        .char_indices()
        .filter(|(_, sign)| sign.is_ascii_digit());
    digits.take(before).last().map_or(0, |(at, _)| at + 1)
}

fn phone_field(number: Signal<String>) -> TextField {
    let selection = signal(Selection::default());
    effect(move || {
        let typed = number.get();
        let shown = masked(&typed);
        if shown != typed {
            let caret = moved_caret(selection.get_untracked().caret, &typed, &shown);
            number.set(shown);
            selection.set(Selection {
                anchor: caret,
                caret,
                ..Selection::default()
            });
        }
    });
    let field = text_field(number).label("Phone").selection(selection);
    field.keyboard(Keyboard::Phone).autofill(Autofill::Phone)
}

pub(crate) fn sample() -> Element {
    let (number, message) = (saved("number", String::new()), signal(None));
    let is_whole = move || number.with(|number| number.len() == MASK.len());
    let save = move || message.set(Some(format!("{} is saved", number.get())));
    page("Who calls?")
        .child(phone_field(number))
        .child(toast(message))
        .footer(button("Save").disabled(move || !is_whole()).on_tap(save))
        .into()
}

//! What is written in the fields of an app, and its keyboard.

use std::fmt::Display;
use std::ops::Range;

use aratu_shell::{EditState, Key, Modifiers, Role};

use super::Headless;
use crate::host::{keyboard, text_input};

impl Headless {
    /// Returns the selected text, if any.
    pub fn selected(&self) -> Option<String> {
        let state = text_input::text_input()?.state;
        let ends = [state.anchor, state.cursor];
        let [from, to] = [ends[0].min(ends[1]), ends[0].max(ends[1])];
        Some(state.text.get(from..to)?.to_owned())
    }

    /// Returns whether a phone would show its soft keyboard now.
    pub fn is_keyboard_shown(&self) -> bool {
        keyboard::is_wanted()
    }

    #[track_caller]
    pub(super) fn expect_focus(&self, what: impl Display) {
        if text_input::has_focus() {
            return;
        }
        let on_screen = self.elements().into_iter();
        let fields = on_screen.filter(|element| element.role == Role::TextField);
        let fields: Vec<String> = fields.map(|field| field.label).collect();
        let first = fields.first();
        let what_to_do = first.map_or_else(
            || format!("there is none among {:?}", self.read()),
            |first| format!("tap one first, as in `app.tap({first:?})`. There are {fields:?}"),
        );
        panic!("no field has the focus, and {what} goes nowhere: {what_to_do}");
    }

    /// Writes `text` in the focused field as the input method of a phone, which may still change it
    /// with the next `compose`. It is there for good once something else happens.
    #[track_caller]
    pub fn compose(&mut self, text: &str) {
        self.expect_focus(format_args!("{text:?}"));
        let Some(input) = text_input::text_input() else {
            return;
        };
        let mut state = input.state;
        let selected = state.anchor.min(state.cursor)..state.anchor.max(state.cursor);
        let over = state.composing.take().unwrap_or(selected);
        let written = over.start..over.start + text.len();
        state.text.replace_range(over, text);
        state.anchor = written.end;
        state.cursor = written.end;
        state.composing = Some(written);
        text_input::restore(state);
        self.flush();
    }

    /// Puts a text in the place of a part of that of the focused field, as the keyboard of a phone does that
    /// corrects a word.
    #[doc(hidden)]
    #[track_caller]
    pub fn correct(&mut self, part: Range<usize>, by: &str) {
        self.expect_focus(format_args!("{by:?}"));
        let state = text_input::text_input().expect("a field").state;
        let mut text = state.text;
        let caret = part.start + by.len();
        text.replace_range(part, by);
        text_input::restore(EditState {
            text,
            anchor: caret,
            cursor: caret,
            composing: None,
        });
        self.flush();
    }

    /// Types into the focused field: `tap` a field first, or the app gives one the focus.
    #[track_caller]
    pub fn type_text(&mut self, text: &str) {
        self.expect_focus(format_args!("{text:?}"));
        text_input::type_text(text);
        self.flush();
    }

    /// Presses a key in the focused field, such as `Key::Enter` to submit it. `Key::Tab` also goes to the
    /// first field when none has the focus.
    #[track_caller]
    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) {
        if key != Key::Tab {
            self.expect_focus(format_args!("{key:?}"));
        }
        text_input::key(key, modifiers);
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use crate::{Headless, Key, Modifiers, column, hide_keyboard, row, signal, text, text_input};

    #[test]
    fn the_keyboard_shows_for_a_field_until_it_is_hidden_or_left() {
        let is_focused = signal(false);
        let mut app = Headless::new(400.0, 100.0, 1.0, move || {
            let field = text_input(signal(String::new())).focused(is_focused);
            let hide = row().size(60.0, 30.0).on_tap(hide_keyboard);
            let field = field.placeholder("Name").size(200.0, 40.0);
            column().child(field).child(hide.child(text("Hide")))
        });
        assert!(!app.is_keyboard_shown());
        app.tap("Name");
        assert!(app.is_keyboard_shown());
        app.tap("Hide");
        assert!(!app.is_keyboard_shown() && is_focused.get());
        app.tap("Name");
        assert!(app.is_keyboard_shown());
        is_focused.set(false);
        app.settle();
        assert!(!app.is_keyboard_shown());
        is_focused.set(true);
        app.settle();
        assert!(app.is_keyboard_shown());
    }

    fn form() -> Headless {
        Headless::new(400.0, 800.0, 1.0, || {
            let field = |name| {
                text_input(signal(String::new()))
                    .placeholder(name)
                    .height(40.0)
            };
            column().child(field("Title")).child(field("Author"))
        })
    }

    #[test]
    #[should_panic(
        expected = "no field has the focus, and \"Dune\" goes nowhere: tap one first, as in \
                    `app.tap(\"Title\")`. There are [\"Title\", \"Author\"]"
    )]
    fn a_text_that_no_field_takes_is_told() {
        form().type_text("Dune");
    }

    #[test]
    #[should_panic(expected = "no field has the focus, and Enter goes nowhere: tap one first")]
    fn a_key_that_no_field_takes_is_told() {
        form().press_key(Key::Enter, Modifiers::default());
    }

    #[test]
    #[should_panic(expected = "goes nowhere: there is none among [\"Low tide\"]")]
    fn a_screen_with_no_field_is_told() {
        Headless::new(400.0, 800.0, 1.0, || text("Low tide")).compose("Dune");
    }

    #[test]
    fn a_tab_finds_the_first_field_by_itself() {
        let mut app = form();
        app.press_key(Key::Tab, Modifiers::default());
        app.type_text("Dune");
        assert_eq!(app.find("Dune").map(|field| field.label), None);
        let title = app.find("Title").expect("the field");
        assert_eq!(title.value, "Dune");
    }

    #[test]
    fn what_a_field_copies_is_pasted_in_another_one_of_the_same_phone() {
        let command = Modifiers {
            command: true,
            ..Modifiers::default()
        };
        let mut app = form();
        app.tap("Title");
        app.type_text("Dune");
        app.press_key(Key::Character('a'), command);
        app.press_key(Key::Character('c'), command);
        app.tap("Author");
        app.press_key(Key::Character('v'), command);
        assert_eq!(
            app.find("Author").map(|field| field.value),
            Some("Dune".into())
        );
        drop(app);
        let mut app = form();
        app.tap("Title");
        app.press_key(Key::Character('v'), command);
        assert_eq!(
            app.find("Title").map(|field| field.value),
            Some(String::new())
        );
    }

    #[test]
    fn a_field_takes_what_is_typed() {
        let name = signal(String::new());
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            column()
                .fill()
                .child(text_input(name).placeholder("Your name").padding(8.0))
        });
        app.tap("Your name");
        app.type_text("Aratu");
        app.press_key(Key::Backspace, Modifiers::default());
        assert_eq!(name.get(), "Arat");
    }
}

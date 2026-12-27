//! What is written in the fields of an app, and its keyboard.

use aratu_shell::{Key, Modifiers};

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

    /// Writes `text` in the focused field as the input method of a phone, which may still change it
    /// with the next `compose`. It is there for good once something else happens.
    pub fn compose(&mut self, text: &str) {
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

    /// Types into the focused field.
    pub fn type_text(&mut self, text: &str) {
        text_input::type_text(text);
        self.flush();
    }

    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) {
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

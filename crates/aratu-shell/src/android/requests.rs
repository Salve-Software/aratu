//! Carries out what the app requested from the shell.

use aratu_android::EditorState;

use super::Runner;
use crate::editor_mirror::EditorOverlay;
use crate::{App, Capitalize, Keyboard, ReturnKey, TextInput};

fn editor_state(input: &TextInput) -> EditorState {
    EditorState {
        text: input.state.text.clone(),
        selection: input.state.selection_in_utf16(),
        composing: None,
    }
}

fn capitals(capitalize: Capitalize) -> i32 {
    match capitalize {
        Capitalize::Never => 0,
        Capitalize::Characters => 0x1000,
        Capitalize::Words => 0x2000,
        Capitalize::Sentences => 0x4000,
    }
}

fn correction(input: &TextInput) -> i32 {
    const CORRECT: i32 = 0x8000;
    const NO_SUGGESTIONS: i32 = 0x8_0000;
    let is_plain = input.keyboard == Keyboard::Text && !input.secure;
    match (input.autocorrect, is_plain) {
        (true, _) => CORRECT,
        (false, true) => NO_SUGGESTIONS,
        (false, false) => 0,
    }
}

fn input_type(input: &TextInput) -> i32 {
    const TEXT: i32 = 0x1;
    const NUMBER: i32 = 0x2;
    const PHONE: i32 = 0x3;
    const SIGNED: i32 = 0x1000;
    const DECIMAL: i32 = 0x2000;
    const URI: i32 = 0x10;
    const EMAIL: i32 = 0x20;
    const PASSWORD: i32 = 0x80;
    const NUMERIC_PASSWORD: i32 = 0x10;
    const CLASS: i32 = 0xf;
    const MULTI_LINE: i32 = 0x2_0000;
    let kind = match (input.keyboard, input.secure) {
        (Keyboard::Number, true) => NUMBER | NUMERIC_PASSWORD,
        (_, true) => TEXT | PASSWORD,
        (Keyboard::Text, false) => TEXT,
        (Keyboard::Number, false) => NUMBER,
        (Keyboard::Decimal, false) => NUMBER | DECIMAL,
        (Keyboard::SignedNumber, false) => NUMBER | SIGNED | DECIMAL,
        (Keyboard::Phone, false) => PHONE,
        (Keyboard::Email, false) => TEXT | EMAIL,
        (Keyboard::Url, false) => TEXT | URI,
    };
    if kind & CLASS != TEXT {
        return kind;
    }
    let lines = if input.multiline { MULTI_LINE } else { 0 };
    kind | capitals(input.capitalize) | correction(input) | lines
}

// One of the `IME_ACTION_` constants of `EditorInfo`.
fn action(key: ReturnKey) -> i32 {
    match key {
        ReturnKey::Go => 2,
        ReturnKey::Search => 3,
        ReturnKey::Send => 4,
        ReturnKey::Next => 5,
        ReturnKey::Return | ReturnKey::Done => 6,
    }
}

impl<A: App> Runner<A> {
    pub(super) fn apply_requests(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            self.wake_at = Some(self.wake_at.map_or(at, |earlier| earlier.min(at)));
        }
        let back = self.session.take_back();
        let input = self.session.take_text_input();
        let aids = input.as_ref();
        let aids = aids.map(|input| self.mirror.changed_overlays(input.as_ref()).collect());
        let aids: Vec<EditorOverlay> = aids.unwrap_or_default();
        let shows_keyboard = self.session.take_shows_keyboard();
        let scale = self.scale();
        let bridge = &self.bridge;
        if let Some(inside) = back {
            bridge.set_can_go_back(inside);
        }
        match input {
            Some(Some(input)) => {
                if let Some(input) = self.mirror.changed_input(&input) {
                    let state = editor_state(input);
                    let kind = [input_type(input), action(input.return_key)];
                    bridge.start_editing(&state, kind, !input.read_only, input.styled.is_some());
                }
            }
            Some(None) => {
                self.mirror.close();
                bridge.stop_editing();
            }
            None => {}
        }
        for aid in aids {
            match aid {
                EditorOverlay::Menu(Some([x, y, width, height])) => {
                    let sides = [x, y, x + width, y + height];
                    bridge.show_menu(sides.map(|side| (side * scale).round() as i32));
                }
                EditorOverlay::Menu(None) => bridge.hide_menu(),
                EditorOverlay::Loupe(Some([x, y, width, height])) => {
                    let middle = [x + width / 2.0, y + height / 2.0].map(|side| side * scale);
                    let bridge = bridge.clone();
                    self.painter.read_window(move || bridge.show_loupe(middle));
                }
                EditorOverlay::Loupe(None) => {
                    self.painter.stop_reading_window();
                    bridge.hide_loupe();
                }
            }
        }
        match shows_keyboard {
            Some(true) => bridge.show_keyboard(),
            Some(false) => bridge.hide_keyboard(),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EditState;

    const CAPITALS: i32 = 0x7000;
    const CORRECTION: i32 = 0x8_8000;

    fn field(keyboard: Keyboard) -> TextInput {
        TextInput {
            number: None,
            autofill: crate::Autofill::Off,
            caret: [0.0; 4],
            frame: [0.0; 4],
            size: 16.0,
            state: EditState::default(),
            keyboard,
            capitalize: Capitalize::Never,
            return_key: ReturnKey::Return,
            autocorrect: false,
            secure: false,
            multiline: false,
            read_only: false,
            styled: None,
            menu: None,
            loupe: None,
        }
    }

    fn kind_of(keyboard: Keyboard, capitalize: Capitalize, secure: bool) -> i32 {
        input_type(&TextInput {
            capitalize,
            secure,
            ..field(keyboard)
        })
    }

    fn correction_of(input: TextInput) -> [i32; 2] {
        [true, false].map(|autocorrect| {
            let input = TextInput {
                autocorrect,
                ..input.clone()
            };
            input_type(&input) & CORRECTION
        })
    }

    #[test]
    fn a_keyboard_with_letters_is_told_of_the_capitals() {
        for (capitalize, flag) in [
            (Capitalize::Never, 0),
            (Capitalize::Characters, 0x1000),
            (Capitalize::Words, 0x2000),
            (Capitalize::Sentences, 0x4000),
        ] {
            for (keyboard, secure) in [
                (Keyboard::Text, false),
                (Keyboard::Text, true),
                (Keyboard::Email, false),
                (Keyboard::Url, false),
            ] {
                let kind = kind_of(keyboard, capitalize, secure);
                assert_eq!(kind & CAPITALS, flag, "{keyboard:?} {capitalize:?}");
            }
        }
    }

    const OF_DIGITS: [Keyboard; 4] = [
        Keyboard::Number,
        Keyboard::Decimal,
        Keyboard::SignedNumber,
        Keyboard::Phone,
    ];

    #[test]
    fn a_keyboard_of_digits_is_not_told_of_capitals() {
        for keyboard in OF_DIGITS {
            let [plain, words] = [Capitalize::Never, Capitalize::Words]
                .map(|capitalize| kind_of(keyboard, capitalize, false));
            assert_eq!(words, plain, "{keyboard:?}");
        }
    }

    #[test]
    fn a_keyboard_with_letters_is_told_whether_to_correct() {
        assert_eq!(correction_of(field(Keyboard::Text)), [0x8000, 0x8_0000]);
        for keyboard in [Keyboard::Email, Keyboard::Url] {
            assert_eq!(correction_of(field(keyboard)), [0x8000, 0], "{keyboard:?}");
        }
    }

    #[test]
    fn a_keyboard_of_digits_is_not_told_of_corrections() {
        for keyboard in OF_DIGITS {
            assert_eq!(correction_of(field(keyboard)), [0, 0], "{keyboard:?}");
        }
    }
}

use aratu_metal::host::KeyPress;

use crate::{Input, Key, Modifiers};

/// The keys an app knows by name, by their virtual key codes.
fn named(code: u16) -> Option<Key> {
    Some(match code {
        36 | 76 => Key::Enter,
        48 => Key::Tab,
        51 => Key::Backspace,
        53 => Key::Escape,
        115 => Key::Home,
        117 => Key::Delete,
        119 => Key::End,
        123 => Key::Left,
        124 => Key::Right,
        125 => Key::Down,
        126 => Key::Up,
        _ => return None,
    })
}

/// The character of a shortcut: the Latin one of the key, if its layout is of another script.
fn shortcut(press: &KeyPress) -> Option<char> {
    let [plain, text] = [&press.unmodified, &press.text].map(|text| text.chars().next());
    let latin = [plain, text].into_iter().flatten().find(char::is_ascii);
    latin.or(plain)
}

/// Whether a text is one to write: AppKit gives keys that write none control or private characters.
fn writes(text: &str) -> bool {
    let silent = |letter: char| letter.is_control() || ('\u{f700}'..='\u{f8ff}').contains(&letter);
    !text.is_empty() && !text.contains(silent)
}

/// What a key means to an app: its name, a shortcut's character, or the text it types.
pub(super) fn input_of(press: KeyPress) -> Option<Input> {
    let modifiers = Modifiers {
        shift: press.shift,
        alt: press.alt,
        command: press.command,
    };
    let key = |key| Input::Key { key, modifiers };
    match named(press.code) {
        Some(named) => Some(key(named)),
        None if press.command => shortcut(&press).map(Key::Character).map(key),
        None => writes(&press.text).then_some(Input::Text(press.text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: u16, text: &str, plain: &str, command: bool) -> KeyPress {
        KeyPress {
            code,
            text: text.into(),
            unmodified: plain.into(),
            command,
            ..KeyPress::default()
        }
    }

    fn with_command(key: Key) -> Option<Input> {
        let modifiers = Modifiers {
            command: true,
            ..Modifiers::default()
        };
        Some(Input::Key { key, modifiers })
    }

    #[test]
    fn a_key_with_a_name_is_told_by_it_and_not_by_what_it_types() {
        let enter = Input::Key {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        };
        assert_eq!(input_of(press(36, "\r", "\r", false)), Some(enter));
        let left = press(123, "\u{f702}", "\u{f702}", true);
        assert_eq!(input_of(left), with_command(Key::Left));
    }

    #[test]
    fn a_key_types_its_text_unless_it_has_none_to_write() {
        let text = |text: &str| Some(Input::Text(text.into()));
        assert_eq!(input_of(press(0, "å", "a", false)), text("å"));
        assert_eq!(input_of(press(49, " ", " ", false)), text(" "));
        assert_eq!(
            input_of(press(0, "\u{1}", "a", false)),
            None,
            "control and A"
        );
        assert_eq!(
            input_of(press(122, "\u{f704}", "\u{f704}", false)),
            None,
            "F1"
        );
        assert_eq!(input_of(press(14, "", "", false)), None, "a dead key");
    }

    #[test]
    fn a_shortcut_is_known_by_the_latin_letter_in_any_layout() {
        let shortcut = |text, plain| input_of(press(8, text, plain, true));
        assert_eq!(shortcut("c", "c"), with_command(Key::Character('c')));
        assert_eq!(shortcut("z", "Z"), with_command(Key::Character('Z')));
        assert_eq!(
            shortcut("c", "с"),
            with_command(Key::Character('c')),
            "Russian"
        );
        assert_eq!(shortcut("é", "é"), with_command(Key::Character('é')));
    }
}

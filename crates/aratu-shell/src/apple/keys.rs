use aratu_metal::host::KeyPress;

use crate::{Input, Key, Modifiers};

fn named_key(code: u16) -> Option<Key> {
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

fn shortcut(press: &KeyPress) -> Option<char> {
    let [plain, text] = [&press.unmodified, &press.text].map(|text| text.chars().next());
    let latin = [plain, text].into_iter().flatten().find(char::is_ascii);
    latin.or(plain)
}

fn is_printable(text: &str) -> bool {
    let silent = |letter: char| letter.is_control() || ('\u{f700}'..='\u{f8ff}').contains(&letter);
    !text.is_empty() && !text.contains(silent)
}

pub(super) fn to_input(press: KeyPress) -> Option<Input> {
    let modifiers = Modifiers {
        shift: press.shift,
        alt: press.alt,
        command: press.command,
    };
    let key = |key| Input::Key { key, modifiers };
    match named_key(press.code) {
        Some(named) => Some(key(named)),
        None if press.command => shortcut(&press).map(Key::Character).map(key),
        None => is_printable(&press.text).then_some(Input::Text(press.text)),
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

    fn with_command(key: Key) -> Input {
        let modifiers = Modifiers {
            command: true,
            ..Modifiers::default()
        };
        Input::Key { key, modifiers }
    }

    #[test]
    fn a_key_with_a_name_is_told_by_it_and_not_by_what_it_types() {
        let enter = Input::Key {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        };
        assert_eq!(to_input(press(36, "\r", "\r", false)), Some(enter));
        let left = press(123, "\u{f702}", "\u{f702}", true);
        assert_eq!(to_input(left), Some(with_command(Key::Left)));
    }

    #[test]
    fn a_key_types_its_text_unless_it_has_none_to_write() {
        let text = |text: &str| Some(Input::Text(text.into()));
        assert_eq!(to_input(press(0, "å", "a", false)), text("å"));
        assert_eq!(to_input(press(49, " ", " ", false)), text(" "));
        assert_eq!(
            to_input(press(0, "\u{1}", "a", false)),
            None,
            "control and A"
        );
        assert_eq!(
            to_input(press(122, "\u{f704}", "\u{f704}", false)),
            None,
            "F1"
        );
        assert_eq!(to_input(press(14, "", "", false)), None, "a dead key");
    }

    #[test]
    fn a_shortcut_is_known_by_the_latin_letter_in_any_layout() {
        let shortcut = |text, plain| to_input(press(8, text, plain, true));
        assert_eq!(shortcut("c", "c"), Some(with_command(Key::Character('c'))));
        assert_eq!(shortcut("z", "Z"), Some(with_command(Key::Character('Z'))));
        assert_eq!(
            shortcut("c", "с"),
            Some(with_command(Key::Character('c'))),
            "Russian"
        );
        assert_eq!(shortcut("é", "é"), Some(with_command(Key::Character('é'))));
    }
}

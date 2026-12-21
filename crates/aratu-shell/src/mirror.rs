use crate::{EditState, Keyboard, TextInput};

/// The editor of the platform that takes text for the focused field, as the invisible fields on
/// iOS and Android do: what it last held and the kind of field it is, so nothing it said is said
/// back to it.
#[derive(Debug, Default)]
pub(crate) struct Mirror {
    state: Option<EditState>,
    kind: (Keyboard, bool),
}

impl Mirror {
    /// The field to give the platform's editor, unless it holds it already.
    pub(crate) fn follow<'a>(&mut self, input: &'a TextInput) -> Option<&'a TextInput> {
        let kind = (input.keyboard, input.secure);
        if self.state.as_ref() == Some(&input.state) && self.kind == kind {
            return None;
        }
        self.state = Some(input.state.clone());
        self.kind = kind;
        Some(input)
    }

    pub(crate) fn heard(&mut self, state: &EditState) {
        self.state = Some(state.clone());
    }

    pub(crate) fn close(&mut self) {
        self.state = None;
    }
}

impl EditState {
    /// From an editor whose offsets are in UTF-16 units, as UIKit's and Android's are; one inside
    /// a character counts as its end.
    pub(crate) fn from_utf16(
        text: String,
        [anchor, cursor]: [i32; 2],
        composing: Option<[i32; 2]>,
    ) -> Self {
        let bytes = |units: i32| {
            let mut seen = 0;
            for (at, character) in text.char_indices() {
                if seen >= units {
                    return at;
                }
                seen += character.len_utf16() as i32;
            }
            text.len()
        };
        let (anchor, cursor) = (bytes(anchor), bytes(cursor));
        let composing = composing
            .map(|[from, to]| bytes(from.min(to))..bytes(from.max(to)))
            .filter(|range| !range.is_empty());
        Self {
            text,
            anchor,
            cursor,
            composing,
        }
    }

    /// The anchor and the cursor in UTF-16 units.
    pub(crate) fn selection_in_utf16(&self) -> [i32; 2] {
        [self.anchor, self.cursor].map(|at| {
            let end = (0..=at.min(self.text.len()))
                .rev()
                .find(|at| self.text.is_char_boundary(*at))
                .unwrap_or(0);
            self.text[..end].encode_utf16().count() as i32
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(text: &str) -> TextInput {
        TextInput {
            caret: [0.0; 4],
            frame: [0.0; 4],
            size: 16.0,
            keyboard: Keyboard::Text,
            secure: false,
            state: EditState {
                text: text.to_owned(),
                anchor: text.len(),
                cursor: text.len(),
                composing: None,
            },
        }
    }

    #[test]
    fn what_the_editor_said_is_not_said_back() {
        let mut mirror = Mirror::default();
        assert_eq!(mirror.follow(&input("a")), Some(&input("a")));
        assert_eq!(mirror.follow(&input("a")), None);
        let secure = TextInput {
            secure: true,
            ..input("a")
        };
        assert!(mirror.follow(&secure).is_some(), "another kind of field");
        assert!(mirror.follow(&input("a")).is_some());

        mirror.heard(&input("ab").state);
        assert_eq!(mirror.follow(&input("ab")), None);
        assert!(mirror.follow(&input("")).is_some(), "the app cleared it");
    }

    #[test]
    fn a_closed_editor_is_told_again() {
        let mut mirror = Mirror::default();
        mirror.follow(&input("a"));
        mirror.close();
        assert!(mirror.follow(&input("a")).is_some());
    }

    #[test]
    fn offsets_in_units_land_on_bytes() {
        let state = EditState::from_utf16("a\u{e9}\u{1f980}b".to_owned(), [1, 4], Some([4, 2]));
        assert_eq!((state.anchor, state.cursor), (1, 7));
        assert_eq!(state.composing, Some(3..7));
        assert_eq!(state.selection_in_utf16(), [1, 4]);
    }

    #[test]
    fn an_offset_inside_a_pair_or_past_the_end_is_kept_in_the_text() {
        let state = EditState::from_utf16("\u{1f980}".to_owned(), [1, 9], None);
        assert_eq!((state.anchor, state.cursor), (4, 4));
        assert_eq!(state.selection_in_utf16(), [2, 2]);
    }

    #[test]
    fn nothing_composed_is_no_range() {
        let state = EditState::from_utf16("abc".to_owned(), [3, 3], Some([2, 2]));
        assert_eq!(state.composing, None);
    }
}

use crate::{EditState, Keyboard, TextInput};

/// What the platform's editor last held, so that nothing it said is said back to it.
#[derive(Debug, Default)]
pub(crate) struct Mirror {
    state: Option<EditState>,
    kind: (Keyboard, [bool; 3]),
    menu: Option<[f32; 4]>,
    loupe: Option<[f32; 4]>,
}

/// Something the platform shows over the text, and what it is over; `None` when it has to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Aid {
    Menu(Option<[f32; 4]>),
    Loupe(Option<[f32; 4]>),
}

impl Mirror {
    /// The field to give the platform's editor, unless it holds it already.
    pub(crate) fn follow<'a>(&mut self, input: &'a TextInput) -> Option<&'a TextInput> {
        let kind = (
            input.keyboard,
            [input.secure, input.multiline, input.read_only],
        );
        if self.state.as_ref() == Some(&input.state) && self.kind == kind {
            return None;
        }
        self.state = Some(input.state.clone());
        self.kind = kind;
        Some(input)
    }

    /// What to show over the text of a field, or of none, and what to put away, when it changed.
    pub(crate) fn follow_aids(&mut self, input: Option<&TextInput>) -> impl Iterator<Item = Aid> {
        let menu = input.and_then(|input| input.menu);
        let loupe = input.and_then(|input| input.loupe);
        let menu_changed = std::mem::replace(&mut self.menu, menu) != menu;
        let loupe_changed = std::mem::replace(&mut self.loupe, loupe) != loupe;
        let menu = menu_changed.then_some(Aid::Menu(menu));
        let loupe = loupe_changed.then_some(Aid::Loupe(loupe));
        loupe.into_iter().chain(menu)
    }

    pub(crate) fn heard(&mut self, state: &EditState) {
        self.state = Some(state.clone());
    }

    /// What the field holds once `text` is in place of a range of it, in UTF-16 units.
    #[cfg_attr(
        target_os = "android",
        expect(
            dead_code,
            reason = "Android's input methods edit a field of their own"
        )
    )]
    pub(crate) fn replaced(&self, text: &str, over: [i32; 2]) -> Option<EditState> {
        let held = &self.state.as_ref()?.text;
        let [one, other] = over.map(|at| byte_at(held, at));
        let (from, to) = (one.min(other), one.max(other));
        let cursor = from + text.len();
        Some(EditState {
            text: [&held[..from], text, &held[to..]].concat(),
            anchor: cursor,
            cursor,
            composing: None,
        })
    }

    pub(crate) fn menu_closed(&mut self) {
        self.menu = None;
    }

    pub(crate) fn close(&mut self) {
        self.state = None;
    }
}

/// Where a place in UTF-16 units is in bytes; one inside a character counts as its end.
fn byte_at(text: &str, units: i32) -> usize {
    let mut seen = 0;
    for (at, character) in text.char_indices() {
        if seen >= units {
            return at;
        }
        seen += character.len_utf16() as i32;
    }
    text.len()
}

impl EditState {
    /// Takes offsets in UTF-16 units, as platforms give them.
    pub(crate) fn from_utf16(
        text: String,
        [anchor, cursor]: [i32; 2],
        composing: Option<[i32; 2]>,
    ) -> Self {
        let bytes = |units| byte_at(&text, units);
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
        [self.anchor, self.cursor].map(|at| self.units_before(at))
    }

    /// The composition in UTF-16 units.
    #[cfg_attr(
        any(target_os = "android", target_os = "ios"),
        expect(
            dead_code,
            reason = "only AppKit is told what its input methods compose"
        )
    )]
    pub(crate) fn composing_in_utf16(&self) -> Option<[i32; 2]> {
        let range = self.composing.as_ref()?;
        Some([range.start, range.end].map(|at| self.units_before(at)))
    }

    fn units_before(&self, at: usize) -> i32 {
        let end = (0..=at.min(self.text.len()))
            .rev()
            .find(|at| self.text.is_char_boundary(*at))
            .unwrap_or(0);
        self.text[..end].encode_utf16().count() as i32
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
            multiline: false,
            read_only: false,
            menu: None,
            loupe: None,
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
        let read_only = TextInput {
            read_only: true,
            ..input("a")
        };
        assert!(
            mirror.follow(&read_only).is_some(),
            "one that takes no writing"
        );
        assert!(mirror.follow(&input("a")).is_some());

        mirror.heard(&input("ab").state);
        assert_eq!(mirror.follow(&input("ab")), None);
        assert!(mirror.follow(&input("")).is_some(), "the app cleared it");
    }

    #[test]
    fn a_menu_and_a_loupe_are_told_when_they_come_move_and_go() {
        let (here, there) = (Some([1.0; 4]), Some([2.0; 4]));
        let mut mirror = Mirror::default();
        let mut follow = |menu, loupe| {
            let input = TextInput {
                menu,
                loupe,
                ..input("a")
            };
            mirror.follow_aids(Some(&input)).collect::<Vec<_>>()
        };
        assert_eq!(follow(None, None), []);
        assert_eq!(follow(None, here), [Aid::Loupe(here)]);
        assert_eq!(follow(None, there), [Aid::Loupe(there)]);
        assert_eq!(follow(here, None), [Aid::Loupe(None), Aid::Menu(here)]);
        assert_eq!(follow(here, None), []);
        assert_eq!(
            mirror.follow_aids(None).collect::<Vec<_>>(),
            [Aid::Menu(None)]
        );

        let shown = TextInput {
            menu: here,
            ..input("a")
        };
        assert_eq!(mirror.follow_aids(Some(&shown)).count(), 1);
        mirror.menu_closed();
        let closed = mirror.follow_aids(Some(&input("a"))).count();
        assert_eq!(closed, 0, "the platform put it away");
        assert_eq!(mirror.follow_aids(Some(&shown)).count(), 1);
    }

    #[test]
    fn a_closed_editor_is_told_again() {
        let mut mirror = Mirror::default();
        mirror.follow(&input("a"));
        mirror.close();
        assert!(mirror.follow(&input("a")).is_some());
    }

    #[test]
    fn an_input_method_writes_over_a_range_of_what_the_field_holds() {
        let mut mirror = Mirror::default();
        assert_eq!(mirror.replaced("\u{e9}", [0, 1]), None, "no field");
        mirror.heard(&input("\u{1f980}cafe").state);
        let written = mirror.replaced("\u{e9}", [5, 6]).expect("a field");
        assert_eq!(written.text, "\u{1f980}caf\u{e9}");
        assert_eq!((written.anchor, written.cursor), (9, 9));
        let past = mirror.replaced("!", [9, 6]).expect("a field");
        assert_eq!(past.text, "\u{1f980}cafe!", "a range past the end");
    }

    #[test]
    fn offsets_in_units_land_on_bytes() {
        let state = EditState::from_utf16("a\u{e9}\u{1f980}b".to_owned(), [1, 4], Some([4, 2]));
        assert_eq!((state.anchor, state.cursor), (1, 7));
        assert_eq!(state.composing, Some(3..7));
        assert_eq!(state.selection_in_utf16(), [1, 4]);
        assert_eq!(state.composing_in_utf16(), Some([2, 4]));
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

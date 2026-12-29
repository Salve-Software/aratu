use crate::{Autofill, Capitalize, EditState, Keyboard, ReturnKey, StyledInput, TextInput};

#[derive(Debug, Default, PartialEq)]
struct Kind {
    number: Option<u32>,
    autofill: Autofill,
    keyboard: Keyboard,
    button: Option<&'static str>,
    capitalize: Capitalize,
    return_key: ReturnKey,
    flags: [bool; 4],
    styled: Option<StyledInput>,
}

#[derive(Debug, Default)]
pub(crate) struct EditorMirror {
    node: Option<usize>,
    state: Option<EditState>,
    kind: Kind,
    menu: Option<[f32; 4]>,
    loupe: Option<[f32; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum EditorOverlay {
    Menu(Option<[f32; 4]>),
    Loupe(Option<[f32; 4]>),
}

impl EditorMirror {
    #[cfg(any(target_vendor = "apple", test))]
    pub(crate) fn changed_input<'a>(&mut self, input: &'a TextInput) -> Option<&'a TextInput> {
        self.replaced_by(input).map(|_| input)
    }

    pub(crate) fn replaced_by(&mut self, input: &TextInput) -> Option<Option<EditState>> {
        let kind = Kind {
            number: input.number,
            autofill: input.autofill,
            keyboard: input.keyboard,
            button: input.button,
            capitalize: input.capitalize,
            return_key: input.return_key,
            flags: [
                input.autocorrect,
                input.secure,
                input.multiline,
                input.read_only,
            ],
            styled: input.styled,
        };
        if self.state.as_ref() == Some(&input.state) && self.kind == kind {
            return None;
        }
        self.kind = kind;
        let had = self.state.replace(input.state.clone());
        let is_same_field = self.node.replace(input.node) == Some(input.node);
        Some(had.filter(|_| is_same_field))
    }

    pub(crate) fn changed_overlays(
        &mut self,
        input: Option<&TextInput>,
    ) -> impl Iterator<Item = EditorOverlay> {
        let menu = input.and_then(|input| input.menu);
        let loupe = input.and_then(|input| input.loupe);
        let menu_changed = std::mem::replace(&mut self.menu, menu) != menu;
        let loupe_changed = std::mem::replace(&mut self.loupe, loupe) != loupe;
        let menu = menu_changed.then_some(EditorOverlay::Menu(menu));
        let loupe = loupe_changed.then_some(EditorOverlay::Loupe(loupe));
        loupe.into_iter().chain(menu)
    }

    #[cfg(target_os = "android")]
    pub(crate) fn state(&self) -> Option<&EditState> {
        self.state.as_ref()
    }

    pub(crate) fn heard(&mut self, state: &EditState) {
        self.state = Some(state.clone());
    }

    #[cfg_attr(
        all(target_os = "android", not(test)),
        expect(
            dead_code,
            reason = "Android's input methods edit a field of their own"
        )
    )]
    pub(crate) fn with_replacement(&self, text: &str, over: [i32; 2]) -> Option<EditState> {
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

    pub(crate) fn selection_in_utf16(&self) -> [i32; 2] {
        [self.anchor, self.cursor].map(|at| self.units_before(at))
    }

    #[cfg_attr(
        all(any(target_os = "android", target_os = "ios"), not(test)),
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
            node: 0,
            number: None,
            autofill: Autofill::Off,
            caret: [0.0; 4],
            frame: [0.0; 4],
            size: 16.0,
            keyboard: Keyboard::Text,
            button: None,
            capitalize: Capitalize::Sentences,
            return_key: ReturnKey::Return,
            autocorrect: true,
            secure: false,
            multiline: false,
            read_only: false,
            styled: None,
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
        let mut mirror = EditorMirror::default();
        assert_eq!(mirror.changed_input(&input("a")), Some(&input("a")));
        assert_eq!(mirror.changed_input(&input("a")), None);
        let secure = TextInput {
            secure: true,
            ..input("a")
        };
        assert!(
            mirror.changed_input(&secure).is_some(),
            "another kind of field"
        );
        assert!(mirror.changed_input(&input("a")).is_some());
        let read_only = TextInput {
            read_only: true,
            ..input("a")
        };
        assert!(
            mirror.changed_input(&read_only).is_some(),
            "one that takes no writing"
        );
        assert!(mirror.changed_input(&input("a")).is_some());
        let without_capitals = TextInput {
            capitalize: Capitalize::Never,
            ..input("a")
        };
        assert!(
            mirror.changed_input(&without_capitals).is_some(),
            "one with other capitals"
        );
        assert!(mirror.changed_input(&input("a")).is_some());
        let leads_on = TextInput {
            return_key: ReturnKey::Next,
            ..input("a")
        };
        assert!(
            mirror.changed_input(&leads_on).is_some(),
            "one with another return key"
        );
        assert!(mirror.changed_input(&input("a")).is_some());
        let as_typed = TextInput {
            autocorrect: false,
            ..input("a")
        };
        assert!(
            mirror.changed_input(&as_typed).is_some(),
            "one that is not corrected"
        );
        assert!(mirror.changed_input(&input("a")).is_some());
        let filled_in = TextInput {
            number: Some(1),
            autofill: Autofill::Username,
            ..input("a")
        };
        assert!(
            mirror.changed_input(&filled_in).is_some(),
            "one that the phone may fill in"
        );
        assert!(mirror.changed_input(&input("a")).is_some());

        mirror.heard(&input("ab").state);
        assert_eq!(mirror.changed_input(&input("ab")), None);
        assert!(
            mirror.changed_input(&input("")).is_some(),
            "the app cleared it"
        );
    }

    #[test]
    fn what_the_editor_had_is_told_for_the_same_field() {
        let mut mirror = EditorMirror::default();
        assert_eq!(mirror.replaced_by(&input("a")), Some(None));
        assert_eq!(mirror.replaced_by(&input("a")), None);
        let had = Some(input("a").state);
        assert_eq!(mirror.replaced_by(&input("A")), Some(had));
        let next = TextInput {
            node: 1,
            ..input("b")
        };
        assert_eq!(mirror.replaced_by(&next), Some(None));
    }

    #[test]
    fn a_menu_and_a_loupe_are_told_when_they_come_move_and_go() {
        let (here, there) = (Some([1.0; 4]), Some([2.0; 4]));
        let mut mirror = EditorMirror::default();
        let mut follow = |menu, loupe| {
            let input = TextInput {
                menu,
                loupe,
                ..input("a")
            };
            mirror.changed_overlays(Some(&input)).collect::<Vec<_>>()
        };
        assert_eq!(follow(None, None), []);
        assert_eq!(follow(None, here), [EditorOverlay::Loupe(here)]);
        assert_eq!(follow(None, there), [EditorOverlay::Loupe(there)]);
        assert_eq!(
            follow(here, None),
            [EditorOverlay::Loupe(None), EditorOverlay::Menu(here)]
        );
        assert_eq!(follow(here, None), []);
        assert_eq!(
            mirror.changed_overlays(None).collect::<Vec<_>>(),
            [EditorOverlay::Menu(None)]
        );

        let shown = TextInput {
            menu: here,
            ..input("a")
        };
        assert_eq!(mirror.changed_overlays(Some(&shown)).count(), 1);
        mirror.menu_closed();
        let closed = mirror.changed_overlays(Some(&input("a"))).count();
        assert_eq!(closed, 0, "the platform put it away");
        assert_eq!(mirror.changed_overlays(Some(&shown)).count(), 1);
    }

    #[test]
    fn a_closed_editor_is_told_again() {
        let mut mirror = EditorMirror::default();
        mirror.changed_input(&input("a"));
        mirror.close();
        assert!(mirror.changed_input(&input("a")).is_some());
    }

    #[test]
    fn an_input_method_writes_over_a_range_of_what_the_field_holds() {
        let mut mirror = EditorMirror::default();
        assert_eq!(mirror.with_replacement("\u{e9}", [0, 1]), None, "no field");
        mirror.heard(&input("\u{1f980}cafe").state);
        let written = mirror.with_replacement("\u{e9}", [5, 6]).expect("a field");
        assert_eq!(written.text, "\u{1f980}caf\u{e9}");
        assert_eq!((written.anchor, written.cursor), (9, 9));
        let past = mirror.with_replacement("!", [9, 6]).expect("a field");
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

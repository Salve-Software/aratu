use std::ops::Range;

use aratu_reactive::Signal;
use aratu_scene::{LayerId, Rgba, Scene};
use aratu_shell::{Capitalize, EditState, Keyboard, ReturnKey};
use aratu_text::Position;
use unicode_segmentation::UnicodeSegmentation;

use super::caret::TextMarks;
use super::typing::Write;
use crate::editing::Editing;
use crate::element::fields::{FieldSpec, Submit, Target};
use crate::host::quad_owners::QuadOwners;
use crate::system::{System, system};

const MASK_CHARACTER: &str = "\u{2022}";

pub(crate) fn mask(text: &str) -> String {
    MASK_CHARACTER.repeat(text.graphemes(true).count())
}

#[derive(Clone, Copy)]
pub(crate) struct FieldColors {
    pub(crate) ink: Rgba,
    pub(crate) tint: Option<Rgba>,
    pub(crate) placeholder: Option<Rgba>,
    pub(crate) selection: Option<Rgba>,
}

impl FieldColors {
    pub(crate) fn tint(self) -> Rgba {
        self.tint.unwrap_or(self.ink)
    }

    pub(crate) fn placeholder(self, has_more_contrast: bool) -> Rgba {
        let Rgba([red, green, blue, alpha]) = self.ink;
        let [part, of] = if has_more_contrast { [3, 4] } else { [2, 5] };
        let faint = Rgba::new(red, green, blue, (u16::from(alpha) * part / of) as u8);
        self.placeholder.unwrap_or(faint)
    }

    fn selection(self) -> Rgba {
        let Rgba([red, green, blue, _]) = self.tint();
        self.selection.unwrap_or(Rgba::new(red, green, blue, 64))
    }
}

fn usual_capitals(is_plain: bool) -> Capitalize {
    if is_plain {
        Capitalize::Sentences
    } else {
        Capitalize::Never
    }
}

pub(crate) struct Field {
    pub(crate) value: Option<Target>,
    pub(crate) focused: Option<Signal<bool>>,
    pub(crate) editing: Editing,
    pub(crate) upstream: bool,
    pub(crate) goal: Option<f32>,
    pub(crate) composing: String,
    pub(crate) tells_composing: bool,
    pub(crate) marked: Option<Range<usize>>,
    placeholder: String,
    pub(crate) on_submit: Option<Submit>,
    pub(crate) on_blur: Option<Submit>,
    pub(crate) keyboard: Keyboard,
    pub(crate) capitalize: Capitalize,
    pub(crate) return_key: Option<ReturnKey>,
    pub(crate) autocorrect: bool,
    pub(crate) secure: bool,
    pub(crate) revealed: bool,
    pub(crate) multiline: bool,
    pub(crate) shows_parts: bool,
    pub(crate) colors: FieldColors,
    pub(crate) has_own_color: bool,
    pub(crate) inside: Option<usize>,
    pub(crate) words: usize,
    pub(crate) layer: LayerId,
    pub(crate) selection: TextMarks,
    pub(crate) caret: TextMarks,
    pub(crate) mark: TextMarks,
}

pub(crate) struct Before {
    pub(crate) text: String,
    pub(crate) caret: usize,
}

impl Field {
    pub(crate) fn new(
        spec: FieldSpec,
        colors: FieldColors,
        inside: Option<usize>,
        words: usize,
        layer: LayerId,
    ) -> Self {
        let is_plain = spec.keyboard == Keyboard::Text && !spec.secure;
        let is_handled = spec.on_submit.is_some() || spec.multiline;
        let is_undone_by_the_system = system() == System::Iphone;
        let writes = matches!(spec.target, Some(Target::Plain(_)));
        let has_steps = writes && !spec.secure && !is_undone_by_the_system;
        Self {
            value: spec.target,
            focused: spec.focused,
            editing: Editing {
                steps: has_steps.then(Box::default),
                ..Editing::default()
            },
            upstream: false,
            goal: None,
            composing: String::new(),
            tells_composing: false,
            marked: None,
            placeholder: spec.placeholder,
            return_key: spec.return_key.or(is_handled.then_some(ReturnKey::Return)),
            on_submit: spec.on_submit,
            on_blur: spec.on_blur,
            keyboard: spec.keyboard,
            capitalize: spec.capitalize.unwrap_or(usual_capitals(is_plain)),
            autocorrect: spec.autocorrect.unwrap_or(is_plain) && !spec.secure,
            secure: spec.secure,
            revealed: false,
            multiline: spec.multiline,
            shows_parts: spec.shows_parts,
            colors,
            has_own_color: spec.color.is_some(),
            inside,
            words,
            layer,
            selection: TextMarks::new(colors.selection()),
            caret: TextMarks::new(colors.tint()),
            mark: TextMarks::new(colors.ink),
        }
    }

    pub(crate) fn without_marks(mut self, scene: &mut Scene, nodes: &mut QuadOwners) -> Self {
        for marks in [&mut self.selection, &mut self.mark, &mut self.caret] {
            marks.take().remove(scene, nodes, self.layer);
        }
        self
    }

    // A field that shows a text of its own has a new one when it is described with another.
    pub(crate) fn go_on_from(&mut self, before: Self) {
        if self.value.is_none() && self.editing.text != before.editing.text {
            return;
        }
        let has_steps = self.editing.steps.is_some();
        self.editing = before.editing;
        let steps = self.editing.steps.take();
        self.editing.steps = has_steps.then(|| steps.unwrap_or_default());
        (self.upstream, self.goal) = (before.upstream, before.goal);
        (self.composing, self.marked) = (before.composing, before.marked);
    }

    pub(crate) fn recolor(&mut self, colors: FieldColors) {
        self.colors = colors;
        self.selection.recolor(colors.selection());
        self.caret.recolor(colors.tint());
        self.mark.recolor(colors.ink);
    }

    pub(crate) fn is_editable(&self) -> bool {
        self.value.is_some()
    }

    pub(crate) fn before(&self) -> Before {
        let is_kept = matches!(self.value, Some(Target::Kept(..)));
        self.before_if(is_kept)
    }

    pub(crate) fn before_if(&self, is_told: bool) -> Before {
        let text = if is_told {
            self.editing.text.as_str()
        } else {
            ""
        };
        Before {
            text: text.to_owned(),
            caret: self.editing.cursor,
        }
    }

    pub(crate) fn written_since(&self, before: &Before) -> Option<Write> {
        Some(match self.value.as_ref()? {
            Target::Plain(value) => Write::Plain(*value, self.editing.text.clone()),
            Target::Kept(_, written) => Write::Kept(written(self, before)?),
        })
    }

    pub(crate) fn placeholder(&self) -> &str {
        &self.placeholder
    }

    pub(crate) fn is_masked(&self) -> bool {
        self.secure && !self.revealed
    }

    pub(crate) fn is_multiline(&self) -> bool {
        self.multiline
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.editing.selection()
    }

    pub(crate) fn cursor(&self) -> Position {
        Position {
            byte: self.editing.cursor,
            upstream: self.upstream,
        }
    }

    // The words of a password are not told.
    pub(crate) fn word_at(&self, at: usize) -> Range<usize> {
        if self.secure {
            0..self.editing.text.len()
        } else {
            self.editing.word_at(at)
        }
    }

    // UIKit puts the caret at the end of a word that is tapped, or before it at its first letter.
    pub(crate) fn edge_near(&self, at: Position) -> Position {
        let word = self.word_at(at.byte);
        let letters = &self.editing.text[word.clone()];
        let first = letters.graphemes(true).next().map_or(0, str::len);
        if at.byte >= word.end || letters.trim().is_empty() {
            at
        } else if at.byte <= word.start + first {
            word.start.into()
        } else {
            Position {
                byte: word.end,
                upstream: true,
            }
        }
    }

    pub(crate) fn select(&mut self, anchor: usize, cursor: usize) {
        (self.editing.anchor, self.editing.cursor) = (anchor, cursor);
        self.upstream = cursor > anchor;
    }

    pub(crate) fn extend(&mut self, anchor: usize, to: Position) -> bool {
        let before = (self.editing.anchor, self.editing.cursor);
        self.editing.anchor = anchor;
        self.editing.place(to.byte, true);
        self.upstream = to.upstream;
        before != (self.editing.anchor, self.editing.cursor)
    }

    pub(crate) fn move_to(&mut self, to: Position) -> bool {
        let before = (self.editing.cursor, self.upstream);
        self.editing.place(to.byte, false);
        self.upstream = to.upstream;
        before != (self.editing.cursor, self.upstream)
    }

    pub(crate) fn drag_to(&mut self, to: Position) -> bool {
        let anchor = self.editing.anchor;
        let cursor = self.cursor();
        let pulled = self.extend(anchor, to);
        if self.editing.selection().is_empty() {
            self.editing.anchor = anchor;
            self.editing.cursor = cursor.byte;
            self.upstream = cursor.upstream;
            return false;
        }
        pulled
    }

    pub(crate) fn masked_text(&self) -> String {
        self.masked(&self.editing.text)
    }

    pub(crate) fn selection_in_utf16(&self) -> [usize; 2] {
        let shown = self.masked_text();
        let place = |at| shown[..self.to_shown(at)].encode_utf16().count();
        [self.editing.anchor, self.editing.cursor].map(place)
    }

    fn masked(&self, text: &str) -> String {
        if self.is_masked() {
            mask(text)
        } else {
            text.to_owned()
        }
    }

    pub(crate) fn to_shown(&self, at: usize) -> usize {
        if self.is_masked() {
            self.editing.text[..at].graphemes(true).count() * MASK_CHARACTER.len()
        } else {
            at
        }
    }

    pub(crate) fn to_typed(&self, at: usize) -> usize {
        if self.editing.text.is_empty() {
            return 0;
        }
        if self.is_masked() {
            self.editing
                .text
                .grapheme_indices(true)
                .nth(at / MASK_CHARACTER.len())
                .map_or(self.editing.text.len(), |(start, _)| start)
        } else {
            at
        }
    }

    pub(crate) fn shown_cursor(&self) -> Position {
        if self.shows_placeholder() {
            return Position::default();
        }
        let composing = self.masked(&self.composing).len();
        Position {
            byte: self.to_shown(self.editing.cursor) + composing,
            upstream: self.upstream,
        }
    }

    pub(crate) fn shows_placeholder(&self) -> bool {
        self.editing.text.is_empty() && self.composing.is_empty()
    }

    pub(crate) fn shows_hint_in_a_line(&self) -> bool {
        self.shows_placeholder() && !self.multiline
    }

    pub(crate) fn shown_text(&self) -> String {
        if self.shows_placeholder() {
            return self.placeholder.clone();
        }
        let mut shown = self.masked(&self.editing.text);
        let composing = self.masked(&self.composing);
        shown.insert_str(self.to_shown(self.editing.cursor), &composing);
        shown
    }

    pub(crate) fn shown_selection(&self) -> Range<usize> {
        let selection = self.editing.selection();
        if self.composing.is_empty() {
            self.to_shown(selection.start)..self.to_shown(selection.end)
        } else {
            0..0
        }
    }

    pub(crate) fn shown_composition(&self) -> Range<usize> {
        match (&self.marked, self.composing.is_empty()) {
            (None, true) => 0..0,
            (Some(marked), true) => self.to_shown(marked.start)..self.to_shown(marked.end),
            (_, false) => self.to_shown(self.editing.cursor)..self.shown_cursor().byte,
        }
    }

    pub(crate) fn edit_state(&self) -> EditState {
        if self.composing.is_empty() {
            return EditState {
                text: self.editing.text.clone(),
                anchor: self.editing.anchor,
                cursor: self.editing.cursor,
                composing: self.marked.clone(),
            };
        }
        let start = self.editing.cursor;
        let cursor = start + self.composing.len();
        let mut text = self.editing.text.clone();
        text.insert_str(start, &self.composing);
        EditState {
            text,
            anchor: cursor,
            cursor,
            composing: Some(start..cursor),
        }
    }

    pub(crate) fn sanitize(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n");
        text.replace(['\r', '\n'], if self.multiline { "\n" } else { " " })
    }

    pub(crate) fn is_composing(&self) -> bool {
        !self.composing.is_empty() || self.marked.is_some()
    }

    pub(crate) fn end_composition(&mut self) {
        self.composing.clear();
        self.marked = None;
        self.upstream = false;
        self.goal = None;
    }
}

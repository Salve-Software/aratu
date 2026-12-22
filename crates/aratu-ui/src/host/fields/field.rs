//! A field by itself: its text, its selection, and what of them shows.

use std::ops::Range;

use aratu_reactive::Signal;
use aratu_scene::{LayerId, Rgba};
use aratu_shell::{EditState, Keyboard};
use aratu_text::Position;
use unicode_segmentation::UnicodeSegmentation;

use super::marks::Marks;
use crate::editing::Editing;
use crate::element::fields::{FieldSpec, Submit};

/// What a secure field shows in place of each character.
const MASK: &str = "\u{2022}";

/// The color behind what is selected, for the text to show through it.
fn faded(tint: Rgba) -> Rgba {
    let Rgba([red, green, blue, _]) = tint;
    Rgba::new(red, green, blue, 64)
}

/// A text field: its signal, if it writes, the edit in progress, its text's node and marks over it.
pub(crate) struct Field {
    pub(crate) value: Option<Signal<String>>,
    pub(crate) focused: Option<Signal<bool>>,
    pub(crate) editing: Editing,
    pub(crate) upstream: bool,
    pub(crate) goal: Option<f32>,
    pub(crate) composing: String,
    pub(crate) marked: Option<Range<usize>>,
    placeholder: String,
    pub(crate) on_submit: Option<Submit>,
    pub(crate) keyboard: Keyboard,
    pub(crate) secure: bool,
    pub(crate) multiline: bool,
    pub(crate) ink: Rgba,
    tint: Option<Rgba>,
    pub(crate) inside: Option<usize>,
    pub(crate) words: usize,
    pub(crate) layer: LayerId,
    pub(crate) selection: Marks,
    pub(crate) caret: Marks,
    pub(crate) mark: Marks,
}

impl Field {
    /// An empty field whose text is in a node, `words`, which a scroll element may be around.
    pub(crate) fn new(
        spec: FieldSpec,
        inside: Option<usize>,
        words: usize,
        layer: LayerId,
    ) -> Self {
        let tint = spec.tint.unwrap_or(spec.ink);
        Self {
            value: spec.writes,
            focused: spec.focused,
            editing: Editing::default(),
            upstream: false,
            goal: None,
            composing: String::new(),
            marked: None,
            placeholder: spec.placeholder,
            on_submit: spec.on_submit,
            keyboard: spec.keyboard,
            secure: spec.secure,
            multiline: spec.multiline,
            ink: spec.ink,
            tint: spec.tint,
            inside,
            words,
            layer,
            selection: Marks::new(faded(tint)),
            caret: Marks::new(tint),
            mark: Marks::new(spec.ink),
        }
    }

    /// Gives its text another color, and the marks that take after it.
    pub(crate) fn recolor(&mut self, ink: Rgba) {
        self.ink = ink;
        self.selection.recolor(faded(self.tint()));
        self.caret.recolor(self.tint());
        self.mark.recolor(ink);
    }

    /// Whether the field takes writing; one that does not is only selected and copied.
    pub(crate) fn writes(&self) -> bool {
        self.value.is_some()
    }

    /// Where an edit of the field goes, with the text it leaves.
    pub(crate) fn written(&self) -> Option<(Signal<String>, String)> {
        Some((self.value?, self.editing.text.clone()))
    }

    pub(crate) fn placeholder(&self) -> &str {
        &self.placeholder
    }

    pub(crate) fn tint(&self) -> Rgba {
        self.tint.unwrap_or(self.ink)
    }

    pub(crate) fn is_secure(&self) -> bool {
        self.secure
    }

    pub(crate) fn is_multiline(&self) -> bool {
        self.multiline
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.editing.selection()
    }

    /// Where the caret is in the text.
    pub(crate) fn cursor(&self) -> Position {
        Position {
            byte: self.editing.cursor,
            upstream: self.upstream,
        }
    }

    pub(crate) fn word_at(&self, at: usize) -> Range<usize> {
        self.editing.word_at(at)
    }

    /// Selects from a byte to another, where the caret goes.
    pub(crate) fn select(&mut self, anchor: usize, cursor: usize) {
        (self.editing.anchor, self.editing.cursor) = (anchor, cursor);
        self.upstream = cursor > anchor;
    }

    /// Selects from a byte to a place, where the caret goes; `false` when it was so.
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

    /// Takes the end of the selection the caret is at to a place, but never to the other end.
    pub(crate) fn pull_to(&mut self, to: Position) -> bool {
        let (before, upstream) = (self.editing.clone(), self.upstream);
        let pulled = self.extend(before.anchor, to);
        if self.editing.selection().is_empty() {
            (self.editing, self.upstream) = (before, upstream);
            return false;
        }
        pulled
    }

    /// What the field holds as others may read it: masked when it is secure.
    pub(crate) fn readable(&self) -> String {
        self.masked(&self.editing.text)
    }

    /// Where the selection starts and where the cursor is, in UTF-16 units of `readable`.
    pub(crate) fn selected_in_utf16(&self) -> [usize; 2] {
        let shown = self.readable();
        let place = |at| shown[..self.shown_index(at)].encode_utf16().count();
        [self.editing.anchor, self.editing.cursor].map(place)
    }

    fn masked(&self, text: &str) -> String {
        match self.secure {
            true => MASK.repeat(text.graphemes(true).count()),
            false => text.to_owned(),
        }
    }

    /// Where an offset in the text is in what the label shows of it.
    pub(crate) fn shown_index(&self, at: usize) -> usize {
        match self.secure {
            true => self.editing.text[..at].graphemes(true).count() * MASK.len(),
            false => at,
        }
    }

    /// Where an offset in what the label shows is in the text.
    pub(crate) fn typed_index(&self, at: usize) -> usize {
        if self.editing.text.is_empty() {
            return 0;
        }
        match self.secure {
            true => self
                .editing
                .text
                .grapheme_indices(true)
                .nth(at / MASK.len())
                .map_or(self.editing.text.len(), |(start, _)| start),
            false => at,
        }
    }

    /// Where the caret is in what the label shows, after a composition at the cursor.
    pub(crate) fn shown_cursor(&self) -> Position {
        if self.shows_placeholder() {
            return Position::default();
        }
        let composing = self.masked(&self.composing).len();
        Position {
            byte: self.shown_index(self.editing.cursor) + composing,
            upstream: self.upstream,
        }
    }

    pub(crate) fn shows_placeholder(&self) -> bool {
        self.editing.text.is_empty() && self.composing.is_empty()
    }

    /// What the label shows: the text with the composition at the cursor, or the placeholder.
    pub(crate) fn shown(&self) -> String {
        if self.shows_placeholder() {
            return self.placeholder.clone();
        }
        let mut shown = self.masked(&self.editing.text);
        let composing = self.masked(&self.composing);
        shown.insert_str(self.shown_index(self.editing.cursor), &composing);
        shown
    }

    /// The part of what the label shows that is selected.
    pub(crate) fn selected(&self) -> Range<usize> {
        let selection = self.editing.selection();
        match self.composing.is_empty() {
            true => self.shown_index(selection.start)..self.shown_index(selection.end),
            false => 0..0,
        }
    }

    /// The part of what the label shows that is being composed.
    pub(crate) fn composed(&self) -> Range<usize> {
        match (&self.marked, self.composing.is_empty()) {
            (None, true) => 0..0,
            (Some(marked), true) => self.shown_index(marked.start)..self.shown_index(marked.end),
            (_, false) => self.shown_index(self.editing.cursor)..self.shown_cursor().byte,
        }
    }

    /// The text itself, with a composition at the cursor in it, for the input method.
    pub(crate) fn state(&self) -> EditState {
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

    /// Text as the field takes it: its own line breaks, or blanks when it has a single line.
    pub(crate) fn accepted(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n");
        text.replace(['\r', '\n'], if self.multiline { "\n" } else { " " })
    }

    /// Whether an input method has something of it in its hands.
    pub(crate) fn is_composing(&self) -> bool {
        !self.composing.is_empty() || self.marked.is_some()
    }

    /// Ends what an input method was composing, and with it the way up or down of the caret.
    pub(crate) fn settle(&mut self) {
        self.composing.clear();
        self.marked = None;
        self.upstream = false;
        self.goal = None;
    }
}

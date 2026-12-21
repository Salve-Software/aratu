use std::ops::Range;
use std::time::{Duration, Instant};

use aratu_reactive::Signal;
use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::{EditState, Key, Keyboard, Modifiers, TextInput};
use unicode_segmentation::UnicodeSegmentation;

use super::{Host, snap};
use crate::editing::{Editing, Unit};
use crate::element::{FieldSpec, Submit};

/// How long the caret shows, and then how long it hides, while nothing is typed.
const BLINK: Duration = Duration::from_millis(530);
const CARET_WIDTH: f32 = 2.0;
/// What a secure field shows in place of each character.
const MASK: &str = "\u{2022}";
/// The line under what an input method is composing, and how far down the line box it sits.
const MARK_HEIGHT: f32 = 1.0;
const MARK_LEVEL: f32 = 0.86;

/// A text field: the signal it edits, the edit in progress, what an input method is composing at
/// the cursor or has marked in the text, and the quads it draws its selection, its caret and the
/// line under a composition with, right above its background.
pub(super) struct Field {
    value: Signal<String>,
    editing: Editing,
    composing: String,
    marked: Option<Range<usize>>,
    placeholder: String,
    on_submit: Option<Submit>,
    keyboard: Keyboard,
    secure: bool,
    ink: Rgba,
    selection: (LayerId, QuadId),
    caret: (LayerId, QuadId),
    mark: (LayerId, QuadId),
}

impl Field {
    pub(super) fn placeholder(&self) -> &str {
        &self.placeholder
    }

    /// What the field holds as others may read it: masked when it is secure.
    pub(super) fn readable(&self) -> String {
        self.masked(&self.editing.text)
    }

    fn masked(&self, text: &str) -> String {
        match self.secure {
            true => MASK.repeat(text.graphemes(true).count()),
            false => text.to_owned(),
        }
    }

    /// Where an offset in the text is in what the label shows of it.
    fn shown_index(&self, at: usize) -> usize {
        match self.secure {
            true => self.editing.text[..at].graphemes(true).count() * MASK.len(),
            false => at,
        }
    }

    /// Where an offset in what the label shows is in the text.
    fn typed_index(&self, at: usize) -> usize {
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
    fn shown_cursor(&self) -> usize {
        self.shown_index(self.editing.cursor) + self.masked(&self.composing).len()
    }

    /// What the label shows: the text with the composition at the cursor, or the placeholder.
    fn shown(&self) -> (String, bool) {
        if self.editing.text.is_empty() && self.composing.is_empty() {
            return (self.placeholder.clone(), true);
        }
        let mut shown = self.masked(&self.editing.text);
        let composing = self.masked(&self.composing);
        shown.insert_str(self.shown_index(self.editing.cursor), &composing);
        (shown, false)
    }

    /// The part of what the label shows that is being composed.
    fn composed(&self) -> Option<Range<usize>> {
        match self.composing.is_empty() {
            true => {
                let marked = self.marked.as_ref()?;
                Some(self.shown_index(marked.start)..self.shown_index(marked.end))
            }
            false => {
                let start = self.shown_index(self.editing.cursor);
                Some(start..self.shown_cursor())
            }
        }
    }

    /// The text itself, with a composition at the cursor in it, for the input method.
    fn state(&self) -> EditState {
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
}

/// What an edit leaves for after the host is released: a value to write, or a field whose
/// `on_submit` to run.
#[derive(Default)]
pub(crate) struct Edited {
    pub(crate) write: Option<(Signal<String>, String)>,
    pub(crate) submit: Option<usize>,
    pub(crate) copy: Option<String>,
}

fn faint(ink: Rgba) -> Rgba {
    let Rgba([red, green, blue, alpha]) = ink;
    Rgba::new(red, green, blue, (u16::from(alpha) * 2 / 5) as u8)
}

fn unit(modifiers: Modifiers) -> Unit {
    match (modifiers.command, modifiers.alt) {
        (true, _) => Unit::Line,
        (false, true) => Unit::Word,
        (false, false) => Unit::Grapheme,
    }
}

impl Host {
    pub(super) fn add_field(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        spec: FieldSpec,
        ink: Rgba,
    ) {
        let layer = self.layer_in(scene, pane);
        let Rgba([red, green, blue, _]) = ink;
        let quads = &mut scene[layer].quads;
        let selection = quads.insert(
            Rect::default(),
            QuadStyle::fill(Rgba::new(red, green, blue, 64)),
        );
        let caret = quads.insert(Rect::default(), QuadStyle::fill(ink));
        let mark = quads.insert(Rect::default(), QuadStyle::fill(ink));
        self.fields.insert(
            node,
            Field {
                value: spec.value,
                editing: Editing::default(),
                composing: String::new(),
                marked: None,
                placeholder: spec.placeholder,
                on_submit: spec.on_submit,
                keyboard: spec.keyboard,
                secure: spec.secure,
                ink,
                selection: (layer, selection),
                caret: (layer, caret),
                mark: (layer, mark),
            },
        );
    }

    pub(super) fn remove_field(&mut self, scene: &mut Scene, node: usize) {
        let Some(field) = self.fields.remove(&node) else {
            return;
        };
        for (layer, quad) in [field.selection, field.caret, field.mark] {
            scene[layer].quads.remove(quad);
        }
        if self.focused == Some(node) {
            self.focused = None;
            self.touch_fields();
        }
    }

    /// The value the field edits changed; from outside it replaces the edit in progress.
    pub(super) fn field_value(&mut self, node: usize, text: String) {
        let Some(field) = self.fields.get_mut(&node) else {
            return;
        };
        if field.editing.text != text {
            field.editing.replace_text(text);
            field.composing.clear();
            field.marked = None;
        }
        self.show_field(node);
    }

    fn show_field(&mut self, node: usize) {
        let Some(field) = self.fields.get(&node) else {
            return;
        };
        let (shown, placeholder) = field.shown();
        let ink = if placeholder {
            faint(field.ink)
        } else {
            field.ink
        };
        self.set_text(node, shown);
        self.set_ink(node, ink);
        self.touch_fields();
    }

    /// Something about the fields or their focus changed.
    fn touch_fields(&mut self) {
        self.fields_stale = true;
        self.fields_revision = self.fields_revision.wrapping_add(1);
    }

    /// Focuses the field under a point and puts its cursor there; anywhere else, the focus
    /// leaves. `true` when a field took the press.
    pub(super) fn press_field(&mut self, scene: &Scene, x: f32, y: f32) -> bool {
        let hit = scene
            .hit_test(x, y)
            .and_then(|hit| self.by_quad.get(&(hit.layer, hit.quad)).copied());
        let mut node = hit;
        while let Some(at) = node
            && !self.fields.contains_key(&at)
        {
            node = self.parents[at];
        }
        let Some(node) = node else {
            self.leave_field();
            return false;
        };
        self.focused = Some(node);
        self.blink_from = Instant::now();
        let field = self.fields.get(&node).expect("a field");
        let [x, y] = self
            .pane_of_layer
            .get(&field.caret.0)
            .and_then(|pane| self.content_at(*pane, [x, y]))
            .unwrap_or([x, y]);
        let index = self.label_of[node]
            .and_then(|label| self.labels[label].as_ref())
            .and_then(|label| {
                let [left, top] = label.origin;
                label.paragraph.index_at(x - left, y - top)
            })
            .unwrap_or(0);
        let field = self.fields.get_mut(&node).expect("a field");
        let index = match field.editing.text.is_empty() {
            true => 0,
            false => field.typed_index(index),
        };
        field.composing.clear();
        field.marked = None;
        field.editing.place(index, false);
        self.show_field(node);
        true
    }

    pub(super) fn leave_field(&mut self) {
        if self.focused.take().is_some() {
            self.touch_fields();
        }
    }

    /// Focuses a field with its cursor at the end, as an assistive technology activating it.
    pub(super) fn focus_field(&mut self, node: usize) {
        let Some(field) = self.fields.get_mut(&node) else {
            return;
        };
        field.composing.clear();
        field.marked = None;
        let end = field.editing.text.len();
        field.editing.place(end, false);
        self.focused = Some(node);
        self.blink_from = Instant::now();
        self.show_field(node);
    }

    /// Applies a key to the focused field.
    pub(super) fn key_field(&mut self, key: Key, modifiers: Modifiers) -> Edited {
        let mut edited = Edited::default();
        let Some(node) = self.focused else {
            return edited;
        };
        let field = self.fields.get_mut(&node).expect("the focused field");
        field.marked = None;
        let before = field.editing.text.clone();
        let (by, extend) = (unit(modifiers), modifiers.shift);
        let editing = &mut field.editing;
        match key {
            Key::Backspace => editing.backspace(by),
            Key::Delete => editing.delete(by),
            Key::Left => editing.left(by, extend),
            Key::Right => editing.right(by, extend),
            Key::Up | Key::Home => editing.left(Unit::Line, extend),
            Key::Down | Key::End => editing.right(Unit::Line, extend),
            Key::Character('a') if modifiers.command => editing.select_all(),
            Key::Character('c' | 'x') if modifiers.command && field.secure => return edited,
            Key::Character('c') if modifiers.command => {
                edited.copy = Some(editing.selected().to_owned());
            }
            Key::Character('x') if modifiers.command => {
                edited.copy = Some(editing.selected().to_owned());
                editing.insert("");
            }
            Key::Enter => edited.submit = Some(node),
            Key::Escape => {
                self.focused = None;
                self.touch_fields();
                return edited;
            }
            Key::Tab | Key::Character(_) => return edited,
        }
        if field.editing.text != before {
            edited.write = Some((field.value, field.editing.text.clone()));
        }
        self.blink_from = Instant::now();
        self.show_field(node);
        edited
    }

    /// Puts typed or committed text in the focused field.
    pub(super) fn type_field(&mut self, text: &str) -> Edited {
        let Some(node) = self.focused else {
            return Edited::default();
        };
        let field = self.fields.get_mut(&node).expect("the focused field");
        field.composing.clear();
        field.marked = None;
        field.editing.insert(text);
        let write = Some((field.value, field.editing.text.clone()));
        self.blink_from = Instant::now();
        self.show_field(node);
        Edited {
            write,
            ..Edited::default()
        }
    }

    /// Shows what an input method composes at the cursor, in place of the selection.
    pub(super) fn compose_field(&mut self, text: &str) -> Edited {
        let Some(node) = self.focused else {
            return Edited::default();
        };
        let field = self.fields.get_mut(&node).expect("the focused field");
        let mut write = None;
        if !text.is_empty() && !field.editing.selection().is_empty() {
            field.editing.insert("");
            write = Some((field.value, field.editing.text.clone()));
        }
        field.composing = text.to_owned();
        self.blink_from = Instant::now();
        self.show_field(node);
        Edited {
            write,
            ..Edited::default()
        }
    }

    /// Takes what an input method that keeps the text itself says the focused field holds now.
    pub(super) fn restore_field(&mut self, state: EditState) -> Edited {
        let Some(node) = self.focused else {
            return Edited::default();
        };
        let field = self.fields.get_mut(&node).expect("the focused field");
        let text = state.text.replace(['\r', '\n'], " ");
        let write = (field.editing.text != text).then(|| (field.value, text.clone()));
        field.composing.clear();
        field.editing.restore(text, state.anchor, state.cursor);
        let text = &field.editing.text;
        field.marked = state
            .composing
            .filter(|range| text.get(range.clone()).is_some_and(|part| !part.is_empty()));
        self.blink_from = Instant::now();
        self.show_field(node);
        Edited {
            write,
            ..Edited::default()
        }
    }

    /// The focused field for the platform's input method: where its caret is and what it holds.
    pub(super) fn text_input(&self) -> Option<TextInput> {
        let node = self.focused?;
        let field = self.fields.get(&node)?;
        let label = self.labels[self.label_of[node]?].as_ref()?;
        let layout = self.tree.unrounded_layout(self.layout_nodes[node]);
        let (outset, inset) = (layout.border, layout.padding);
        let frame = self.frames[node];
        let [left, top] = [outset.left + inset.left, outset.top + inset.top];
        let text = Rect::new(
            frame.x + left,
            frame.y + top,
            (frame.w - left - outset.right - inset.right).max(0.0),
            (frame.h - top - outset.bottom - inset.bottom).max(0.0),
        );
        let text = match self.pane_of_layer.get(&field.caret.0) {
            Some(pane) => self.shown_rect(*pane, text),
            None => text,
        };
        Some(TextInput {
            caret: self.caret_area()?,
            frame: [text.x, text.y, text.w, text.h],
            size: label.paragraph.size(),
            state: field.state(),
            keyboard: field.keyboard,
            secure: field.secure,
        })
    }

    pub(super) fn take_submit(&mut self, node: usize) -> Option<(Submit, String)> {
        let field = self.fields.get_mut(&node)?;
        let handler = field.on_submit.take()?;
        Some((handler, field.editing.text.clone()))
    }

    pub(super) fn give_back_submit(&mut self, node: usize, handler: Submit) {
        if let Some(field) = self.fields.get_mut(&node) {
            field.on_submit = Some(handler);
        }
    }

    fn caret_shows(&self, now: Instant) -> bool {
        let phase = now.saturating_duration_since(self.blink_from).as_millis() / BLINK.as_millis();
        phase.is_multiple_of(2)
    }

    /// When the caret next shows or hides, while a field has the focus.
    pub(super) fn next_blink(&self, now: Instant) -> Option<Instant> {
        self.focused?;
        let since = now.saturating_duration_since(self.blink_from).as_millis();
        let phases = since / BLINK.as_millis() + 1;
        let next = BLINK.as_millis() * phases;
        Some(self.blink_from + Duration::from_millis(next as u64))
    }

    /// The caret of the focused field in the window, for the input method's window.
    pub(super) fn caret_area(&self) -> Option<[f32; 4]> {
        let node = self.focused?;
        let field = self.fields.get(&node)?;
        let label = self.labels[self.label_of[node]?].as_ref()?;
        let index = if field.shown().1 {
            0
        } else {
            field.shown_cursor()
        };
        let [x, top, height] = label.paragraph.caret(index)?;
        let [left, down] = label.origin;
        let caret = Rect::new(left + x, down + top, CARET_WIDTH, height);
        let caret = match self.pane_of_layer.get(&field.caret.0) {
            Some(pane) => self.shown_rect(*pane, caret),
            None => caret,
        };
        Some([caret.x, caret.y, caret.w, caret.h])
    }

    /// Puts each field's caret and selection where its text is now, or hides them.
    pub(super) fn place_fields(&mut self, scene: &mut Scene, scale: f32) {
        if !self.fields_stale && self.focused.is_none() {
            return;
        }
        self.fields_stale = false;
        let blinking_on = self.caret_shows(Instant::now());
        for (node, field) in &self.fields {
            let focused = self.focused == Some(*node);
            let label = self.label_of[*node]
                .and_then(|label| self.labels[label].as_ref())
                .filter(|_| focused);
            let mut caret = Rect::default();
            let mut selection = Rect::default();
            let mut mark = Rect::default();
            if let (Some(label), Some(range)) = (label, field.composed()) {
                let [left, top] = label.origin;
                label.paragraph.highlight(range, |rect| {
                    if mark.w <= 0.0 {
                        let down = rect.y + rect.h * MARK_LEVEL;
                        mark = Rect::new(left + rect.x, top + down, rect.w, MARK_HEIGHT);
                    }
                });
            }
            if let Some(label) = label {
                let [left, top] = label.origin;
                let placeholder = field.shown().1;
                let selected = field.editing.selection();
                let range = field.shown_index(selected.start)..field.shown_index(selected.end);
                if range.is_empty() || !field.composing.is_empty() {
                    let index = match placeholder {
                        true => 0,
                        false => field.shown_cursor(),
                    };
                    if blinking_on && let Some([x, down, height]) = label.paragraph.caret(index) {
                        caret = Rect::new(
                            left + x - CARET_WIDTH / 2.0,
                            top + down,
                            CARET_WIDTH,
                            height,
                        );
                    }
                } else if !placeholder {
                    label.paragraph.highlight(range, |rect| {
                        if selection.w <= 0.0 {
                            selection = rect.at(left + rect.x, top + rect.y);
                        }
                    });
                }
            }
            let (layer, quad) = field.caret;
            scene[layer].quads.set_rect(quad, snap(caret, scale));
            let (layer, quad) = field.selection;
            scene[layer].quads.set_rect(quad, snap(selection, scale));
            let (layer, quad) = field.mark;
            scene[layer].quads.set_rect(quad, snap(mark, scale));
        }
    }
}

//! Edits by keys, input methods and assistive technologies.

use std::ops::Range;

use aratu_reactive::Signal;
use aratu_shell::{Autofill, EditState, Key, Modifiers, TextInput};
use aratu_text::{Paragraph, Position, TextSystem};

use super::field::Field;
use crate::editing::Unit;
use crate::element::fields::{Submit, Target};
use crate::host::Host;
use crate::host::nodes::NodeRef;
use crate::rich::OBJECT;
use crate::system::{System, system};

#[derive(Default)]
pub(crate) struct EditOutcome {
    pub(crate) write: Option<Write>,
    pub(crate) submit: Option<usize>,
    pub(crate) copy: Option<String>,
}

// The text that a signal gets, or what tells who keeps the text.
pub(crate) enum Write {
    Plain(Signal<String>, String),
    Kept(Box<dyn FnOnce()>),
}

impl EditOutcome {
    pub(super) fn writing(write: Option<Write>) -> Self {
        Self {
            write,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy)]
enum CaretMove {
    LeftEnd,
    RightEnd,
    Up,
    Down,
}

type CaretTarget = (Position, Option<f32>);

const INTO_A_ROW: f32 = 0.5;

struct CaretRow {
    row: Range<usize>,
    is_from_right: bool,
    wraps: bool,
    beyond: Option<CaretTarget>,
}

enum FieldRequest {
    Nothing,
    Copy(String),
    Submit,
}

impl Field {
    fn press(&mut self, key: Key, modifiers: Modifiers, around: CaretRow) -> Option<FieldRequest> {
        let (command, extend) = (modifiers.command, modifiers.shift);
        let key = match key {
            Key::Left if around.is_from_right => Key::Right,
            Key::Right if around.is_from_right => Key::Left,
            other => other,
        };
        let ends = key == Key::End || (key == Key::Right && command);
        (self.goal, self.upstream) = (None, ends && around.wraps);
        let whole = Unit::Line(0..self.editing.text.len());
        let row = Unit::Line(around.row);
        let by = match (command, modifiers.alt) {
            (true, _) => row.clone(),
            (false, true) => Unit::Word,
            (false, false) => Unit::Grapheme,
        };
        match key {
            Key::Backspace => self.editing.backspace(by),
            Key::Delete => self.editing.delete(by),
            Key::Left => self.editing.left(by, extend),
            Key::Right => self.editing.right(by, extend),
            Key::Home => self.editing.left(row, extend),
            Key::End => self.editing.right(row, extend),
            Key::Up | Key::Down => match around.beyond {
                Some((to, across)) => {
                    self.editing.place(to.byte, extend);
                    (self.goal, self.upstream) = (across, to.upstream);
                }
                None if key == Key::Up => self.editing.left(whole, extend),
                None => self.editing.right(whole, extend),
            },
            Key::Enter if self.multiline && !command => self.editing.insert("\n"),
            Key::Enter => return Some(FieldRequest::Submit),
            Key::Character(letter) if command => return self.command(letter, extend),
            Key::Tab | Key::Escape | Key::Character(_) => return None,
        }
        Some(FieldRequest::Nothing)
    }

    fn command(&mut self, letter: char, has_shift: bool) -> Option<FieldRequest> {
        match letter {
            'z' if !has_shift => {
                self.editing.undo();
                Some(FieldRequest::Nothing)
            }
            'z' | 'y' => {
                self.editing.redo();
                Some(FieldRequest::Nothing)
            }
            'a' => {
                self.editing.select(0..self.editing.text.len());
                Some(FieldRequest::Nothing)
            }
            'c' | 'x' if !self.secure => {
                let copied = self.editing.selected().replace(OBJECT, "");
                if letter == 'x' {
                    self.editing.insert("");
                }
                Some(FieldRequest::Copy(copied))
            }
            _ => None,
        }
    }
}

fn edits_text(key: Key, modifiers: Modifiers) -> bool {
    matches!(key, Key::Backspace | Key::Delete | Key::Enter)
        || modifiers.command && matches!(key, Key::Character('x' | 'y' | 'z'))
}

fn caret_target(
    way: CaretMove,
    text: &TextSystem,
    paragraph: &Paragraph,
    from: Position,
    goal: Option<f32>,
) -> CaretTarget {
    let [x, top, height] = text.caret(paragraph, from);
    let middle = top + height / 2.0;
    let y = match way {
        CaretMove::LeftEnd => return (text.position_at(paragraph, f32::MIN, middle), None),
        CaretMove::RightEnd => return (text.position_at(paragraph, f32::MAX, middle), None),
        CaretMove::Up => top - INTO_A_ROW,
        CaretMove::Down => paragraph.next_row_from(top + height) + INTO_A_ROW,
    };
    let goal = goal.unwrap_or(x);
    let (_, bottom) = paragraph.extent();
    let to = match () {
        () if y < 0.0 => 0.into(),
        () if y >= bottom => paragraph.text().len().into(),
        () => text.position_at(paragraph, goal, y),
    };
    (to, Some(goal))
}

impl Host {
    fn caret_target(&self, node: usize, way: CaretMove) -> Option<CaretTarget> {
        let (field, label) = self.field_and_label(node)?;
        let (text, from) = (self.labels.system.as_ref()?, field.shown_cursor());
        let (to, goal) = caret_target(way, text, &label.paragraph, from, field.goal);
        let byte = field.to_typed(to.byte);
        Some((Position { byte, ..to }, goal))
    }

    fn caret_row(&self, node: usize, beyond: Option<CaretMove>) -> CaretRow {
        let is_from_right = self.field_and_label(node).is_some_and(|(field, label)| {
            let paragraph = &label.paragraph;
            paragraph.runs_from_right_at(field.shown_cursor())
        });
        let mut ends = [CaretMove::LeftEnd, CaretMove::RightEnd];
        if is_from_right {
            ends.reverse();
        }
        let [start, end] = ends.map(|way| self.caret_target(node, way));
        let row = start.zip(end);
        let row = row.map_or(0..0, |((start, _), (end, _))| start.byte..end.byte);
        CaretRow {
            row,
            is_from_right,
            wraps: end.is_some_and(|(end, _)| end.upstream),
            beyond: beyond.and_then(|way| self.caret_target(node, way)),
        }
    }

    pub(crate) fn apply_key(&mut self, key: Key, modifiers: Modifiers) -> EditOutcome {
        if key == Key::Tab {
            self.go_by_tab(modifiers.shift);
            return EditOutcome::default();
        }
        let Some(node) = self.fields.focused else {
            return EditOutcome::default();
        };
        let is_edit = edits_text(key, modifiers);
        if is_edit && !self.fields[node].is_editable() {
            return EditOutcome::default();
        }
        self.hide_handles();
        if self.fields[node].is_composing() {
            self.fields[node].end_composition();
            self.show_field(node);
        }
        if key == Key::Escape {
            self.leave_field();
            return EditOutcome::default();
        }
        let beyond = match (self.fields[node].multiline && !modifiers.command, key) {
            (true, Key::Up) => Some(CaretMove::Up),
            (true, Key::Down) => Some(CaretMove::Down),
            _ => None,
        };
        let around = self.caret_row(node, beyond);
        let field = &mut self.fields[node];
        let before = field.before_if(is_edit);
        let Some(asked) = field.press(key, modifiers, around) else {
            return EditOutcome::default();
        };
        let is_new = is_edit && field.editing.text != before.text;
        let is_kept = matches!(field.value, Some(Target::Kept(..)));
        let is_told = is_new || is_kept && key == Key::Backspace;
        let write = is_told.then(|| field.written_since(&before)).flatten();
        let mut edited = EditOutcome::writing(write);
        match asked {
            FieldRequest::Nothing => {}
            FieldRequest::Copy(copied) => edited.copy = Some(copied),
            FieldRequest::Submit => edited.submit = Some(node),
        }
        self.show_edit(node);
        edited
    }

    pub(crate) fn insert_text(&mut self, text: &str) -> EditOutcome {
        let Some(node) = self.editing_field() else {
            return EditOutcome::default();
        };
        self.hide_handles();
        let field = &mut self.fields[node];
        field.end_composition();
        let text = field.sanitize(text);
        let before = field.before();
        field.editing.insert(&text);
        let write = field.written_since(&before);
        self.show_edit(node);
        EditOutcome::writing(write)
    }

    pub(crate) fn replace_text(&mut self, target: NodeRef, text: &str) -> EditOutcome {
        let node = target.node;
        let holds = self.is_alive(target) && !self.is_disabled(node);
        let field = self.fields.by_node.get_mut(&node);
        let Some(field) = field.filter(|field| holds && field.is_editable()) else {
            return EditOutcome::default();
        };
        field.end_composition();
        let text = field.sanitize(text);
        let before = field.before();
        field.editing.select(0..field.editing.text.len());
        field.editing.insert(&text);
        let write = field.written_since(&before);
        if self.fields.focused == Some(node) {
            self.hide_handles();
            self.show_edit(node);
        } else {
            self.show_field(node);
        }
        EditOutcome::writing(write)
    }

    pub(crate) fn set_composition(&mut self, text: &str) -> EditOutcome {
        let Some(node) = self.editing_field() else {
            return EditOutcome::default();
        };
        self.hide_handles();
        let field = &mut self.fields[node];
        let mut write = None;
        if !text.is_empty() && !field.editing.selection().is_empty() {
            let before = field.before();
            field.editing.insert("");
            write = field.written_since(&before);
        }
        text.clone_into(&mut field.composing);
        self.show_edit(node);
        EditOutcome::writing(write)
    }

    pub(crate) fn restore_edit_state(&mut self, state: EditState) -> EditOutcome {
        let Some(node) = self.fields.focused else {
            return EditOutcome::default();
        };
        let field = &mut self.fields[node];
        let text = if field.multiline {
            state.text
        } else {
            state.text.replace(['\r', '\n'], " ")
        };
        let is_other = field.editing.text != text;
        if is_other && !field.is_editable() {
            return EditOutcome::default();
        }
        field.end_composition();
        let (before, selection) = (field.before(), field.editing.selection());
        let places = (state.anchor, state.cursor);
        field.editing.restore(text, places);
        let moved = field.editing.selection() != selection;
        let text = &field.editing.text;
        let composed =
            |range: &Range<usize>| text.get(range.clone()).is_some_and(|it| !it.is_empty());
        field.marked = state.composing.filter(composed);
        let write = is_other.then(|| field.written_since(&before)).flatten();
        match (is_other, moved) {
            (true, _) => self.hide_handles(),
            (false, true) => self.selection_changed(),
            (false, false) => {}
        }
        self.show_edit(node);
        EditOutcome::writing(write)
    }

    pub(crate) fn put_caret(&mut self, at: usize) {
        if let Some(node) = self.fields.focused {
            self.fields[node].select_nearest([at; 2]);
            self.show_edit(node);
        }
    }

    pub(crate) fn text_input(&self) -> Option<TextInput> {
        let node = self.fields.focused?;
        let (field, label) = self.field_and_label(node)?;
        let (outer, around) = match field.inside {
            Some(inside) => (self.panes[self.panes.of_node.get(inside)?].parent, inside),
            None => (self.panes.of_layer.get(field.layer)?, field.words),
        };
        let text = self.to_window_rect(outer, self.nodes.frames[around]);
        let autofill = self.fields.purpose;
        let typing = field.typing_for(autofill);
        let return_key = self.return_key(field);
        let has_button =
            system() == System::Iphone && typing.keyboard.is_pad() && field.is_editable();
        let hooks = self.fields.hooks.filter(|_| has_button);
        Some(TextInput {
            node,
            number: field.number.filter(|_| autofill != Autofill::Off),
            autofill,
            caret: self.caret_area()?,
            frame: [text.x, text.y, text.w, text.h],
            size: label.paragraph.font_size(),
            state: field.edit_state(),
            keyboard: typing.keyboard,
            button: hooks.map(|hooks| (hooks.word_for)(return_key)),
            capitalize: typing.capitalize,
            return_key,
            autocorrect: typing.autocorrect,
            secure: field.secure,
            multiline: field.multiline,
            read_only: !field.is_editable(),
            styled: match &field.value {
                Some(Target::Kept(keeper, _)) => Some(keeper.steps()),
                _ => None,
            },
            menu: self.menu_area(),
            loupe: self.loupe_area(),
        })
    }

    // A field that has nothing to do with it goes on to the next one, or ends.
    pub(crate) fn take_submit(&mut self, node: usize) -> Option<(Submit, String)> {
        let field = self.fields.by_node.get_mut(&node)?;
        let Some(handler) = field.on_submit.take() else {
            if !field.multiline {
                self.end_field();
            }
            return None;
        };
        Some((handler, field.editing.text.clone()))
    }

    pub(crate) fn restore_submit(&mut self, node: usize, handler: Submit) {
        if let Some(field) = self.fields.by_node.get_mut(&node) {
            field.on_submit = Some(handler);
        }
    }
}

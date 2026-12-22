//! What keys, input methods and assistive technologies write in a field.

use std::ops::Range;

use aratu_reactive::Signal;
use aratu_shell::{EditState, Key, Modifiers, TextInput};
use aratu_text::{Paragraph, Position};

use super::field::Field;
use crate::editing::Unit;
use crate::element::fields::Submit;
use crate::host::Host;
use crate::host::nodes::NodeRef;

/// What an edit leaves for after the host is released.
#[derive(Default)]
pub(crate) struct Edited {
    pub(crate) write: Option<(Signal<String>, String)>,
    pub(crate) submit: Option<usize>,
    pub(crate) copy: Option<String>,
}

impl Edited {
    fn writing(write: Option<(Signal<String>, String)>) -> Self {
        Self {
            write,
            ..Self::default()
        }
    }
}

/// Where a key takes the caret of a text laid out in rows.
#[derive(Clone, Copy)]
enum Way {
    RowStart,
    RowEnd,
    Up,
    Down,
}

/// A place in a text, and how far across to stay when the caret goes up or down again.
type Landing = (Position, Option<f32>);

/// The row a caret is in, whether it ends where the next one starts, and where up or down leads.
struct Around {
    row: Range<usize>,
    wraps: bool,
    beyond: Option<Landing>,
}

/// What a key has done that the field cannot do by itself.
enum Asked {
    Nothing,
    Copy(String),
    Submit,
}

impl Field {
    /// Does what a key asks of the text and of the caret; `None` when it asks for nothing here.
    fn press(&mut self, key: Key, modifiers: Modifiers, around: Around) -> Option<Asked> {
        let (command, extend) = (modifiers.command, modifiers.shift);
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
            Key::Enter => return Some(Asked::Submit),
            Key::Character(letter) if command => return self.command(letter),
            Key::Tab | Key::Escape | Key::Character(_) => return None,
        }
        Some(Asked::Nothing)
    }

    /// Does what a letter asks with the command key; what a secure field holds is not copied.
    fn command(&mut self, letter: char) -> Option<Asked> {
        match letter {
            'a' => {
                self.editing.select(0..self.editing.text.len());
                Some(Asked::Nothing)
            }
            'c' | 'x' if !self.secure => {
                let copied = self.editing.selected().to_owned();
                if letter == 'x' {
                    self.editing.insert("");
                }
                Some(Asked::Copy(copied))
            }
            _ => None,
        }
    }
}

/// Whether a key would change the text of a field.
fn writes(key: Key, modifiers: Modifiers) -> bool {
    matches!(key, Key::Backspace | Key::Delete | Key::Enter)
        || (modifiers.command && key == Key::Character('x'))
}

/// The place `way` of a caret, and how far across it aims.
fn follow(
    way: Way,
    paragraph: &Paragraph,
    text: &str,
    from: Position,
    goal: Option<f32>,
) -> Landing {
    let [x, top, height] = paragraph.caret(text, from);
    let middle = top + height / 2.0;
    let y = match way {
        Way::RowStart => return (paragraph.position_at(text, f32::MIN, middle), None),
        Way::RowEnd => return (paragraph.position_at(text, f32::MAX, middle), None),
        Way::Up => middle - height,
        Way::Down => middle + height,
    };
    let goal = goal.unwrap_or(x);
    let (_, bottom) = paragraph.extent();
    let to = match () {
        () if y < 0.0 => 0.into(),
        () if y >= bottom => text.len().into(),
        () => paragraph.position_at(text, goal, y),
    };
    (to, Some(goal))
}

impl Host {
    /// Where a key takes the caret of a field, in its text.
    fn way_from(&self, node: usize, way: Way) -> Option<Landing> {
        let (field, label) = self.field_and_label(node)?;
        let (paragraph, text) = (&label.paragraph, label.content.as_str());
        let (to, goal) = follow(way, paragraph, text, field.shown_cursor(), field.goal);
        let byte = field.typed_index(to.byte);
        Some((Position { byte, ..to }, goal))
    }

    /// What is around the caret of a field, for a key that goes up or down if that is `beyond`.
    fn around(&self, node: usize, beyond: Option<Way>) -> Around {
        let [start, end] = [Way::RowStart, Way::RowEnd].map(|way| self.way_from(node, way));
        let row = start.zip(end);
        let row = row.map_or(0..0, |((start, _), (end, _))| start.byte..end.byte);
        Around {
            row,
            wraps: end.is_some_and(|(end, _)| end.upstream),
            beyond: beyond.and_then(|way| self.way_from(node, way)),
        }
    }

    /// Applies a key to the focused field; one that takes no writing only moves and copies.
    pub(crate) fn key_field(&mut self, key: Key, modifiers: Modifiers) -> Edited {
        let Some(node) = self.fields.focused else {
            return Edited::default();
        };
        if writes(key, modifiers) && !self.fields[node].writes() {
            return Edited::default();
        }
        self.put_handles_away();
        if self.fields[node].is_composing() {
            self.fields[node].settle();
            self.show_field(node);
        }
        if key == Key::Escape {
            self.leave_field();
            return Edited::default();
        }
        let beyond = match (self.fields[node].multiline && !modifiers.command, key) {
            (true, Key::Up) => Some(Way::Up),
            (true, Key::Down) => Some(Way::Down),
            _ => None,
        };
        let around = self.around(node, beyond);
        let field = &mut self.fields[node];
        let before = field.editing.text.clone();
        let Some(asked) = field.press(key, modifiers, around) else {
            return Edited::default();
        };
        let mut edited = Edited::writing(field.written().filter(|(_, text)| *text != before));
        match asked {
            Asked::Nothing => {}
            Asked::Copy(copied) => edited.copy = Some(copied),
            Asked::Submit => edited.submit = Some(node),
        }
        self.show_edited(node);
        edited
    }

    /// Puts typed or committed text in the focused field.
    pub(crate) fn type_field(&mut self, text: &str) -> Edited {
        let Some(node) = self.writing() else {
            return Edited::default();
        };
        self.put_handles_away();
        let field = &mut self.fields[node];
        field.settle();
        let text = field.accepted(text);
        field.editing.insert(&text);
        let write = field.written();
        self.show_edited(node);
        Edited::writing(write)
    }

    /// Replaces all a field holds, focused or not, as an assistive technology writes in it.
    pub(crate) fn write_field(&mut self, target: NodeRef, text: &str) -> Edited {
        let (node, holds) = (target.node, self.holds(target));
        let field = self.fields.by_node.get_mut(&node);
        let Some(field) = field.filter(|field| holds && field.writes()) else {
            return Edited::default();
        };
        field.settle();
        let text = field.accepted(text);
        field.editing.select(0..field.editing.text.len());
        field.editing.insert(&text);
        let write = field.written();
        match self.fields.focused == Some(node) {
            true => {
                self.put_handles_away();
                self.show_edited(node);
            }
            false => self.show_field(node),
        }
        Edited::writing(write)
    }

    /// Shows what an input method composes at the cursor, in place of the selection.
    pub(crate) fn compose_field(&mut self, text: &str) -> Edited {
        let Some(node) = self.writing() else {
            return Edited::default();
        };
        self.put_handles_away();
        let field = &mut self.fields[node];
        let mut write = None;
        if !text.is_empty() && !field.editing.selection().is_empty() {
            field.editing.insert("");
            write = field.written();
        }
        field.composing = text.to_owned();
        self.show_edited(node);
        Edited::writing(write)
    }

    /// Takes what an input method says the focused field holds; of a read-only one, the selection.
    pub(crate) fn restore_field(&mut self, state: EditState) -> Edited {
        let Some(node) = self.fields.focused else {
            return Edited::default();
        };
        let field = &mut self.fields[node];
        let text = match field.multiline {
            true => state.text,
            false => state.text.replace(['\r', '\n'], " "),
        };
        let is_other = field.editing.text != text;
        if is_other && !field.writes() {
            return Edited::default();
        }
        field.settle();
        let before = field.editing.selection();
        field.editing.restore(text, state.anchor, state.cursor);
        let moved = field.editing.selection() != before;
        let text = &field.editing.text;
        let composed =
            |range: &Range<usize>| text.get(range.clone()).is_some_and(|it| !it.is_empty());
        field.marked = state.composing.filter(composed);
        let write = field.written().filter(|_| is_other);
        match (is_other, moved) {
            (true, _) => self.put_handles_away(),
            (false, true) => self.selected_elsewhere(),
            (false, false) => {}
        }
        self.show_edited(node);
        Edited::writing(write)
    }

    /// The focused field for the platform's input method: where its caret is and what it holds.
    pub(crate) fn text_input(&self) -> Option<TextInput> {
        let node = self.fields.focused?;
        let (field, label) = self.field_and_label(node)?;
        let (outer, around) = match field.inside {
            Some(inside) => (self.panes[self.panes.of_node[inside]?].parent, inside),
            None => (*self.panes.of_layer.get(&field.layer)?, field.words),
        };
        let text = self.shown_rect(outer, self.nodes.frames[around]);
        Some(TextInput {
            caret: self.caret_area()?,
            frame: [text.x, text.y, text.w, text.h],
            size: label.paragraph.font_size(),
            state: field.state(),
            keyboard: field.keyboard,
            secure: field.secure,
            multiline: field.multiline,
            read_only: !field.writes(),
            menu: self.menu_area(),
            loupe: self.loupe_area(),
        })
    }

    pub(crate) fn take_submit(&mut self, node: usize) -> Option<(Submit, String)> {
        let field = self.fields.by_node.get_mut(&node)?;
        let handler = field.on_submit.take()?;
        Some((handler, field.editing.text.clone()))
    }

    pub(crate) fn give_back_submit(&mut self, node: usize, handler: Submit) {
        if let Some(field) = self.fields.by_node.get_mut(&node) {
            field.on_submit = Some(handler);
        }
    }
}

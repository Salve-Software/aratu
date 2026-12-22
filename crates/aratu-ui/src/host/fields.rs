//! Fields to write in or to select: what each holds, and the one that has the focus.

pub(crate) mod field;
mod focus;
pub(crate) mod marks;
pub(crate) mod typing;

use std::ops::{Index, IndexMut};
use std::time::Instant;

use aratu_reactive::Signal;
use aratu_scene::{Rgba, Scene};
use rustc_hash::FxHashMap;

use super::Host;
use super::bindings::Binding;
use super::handles::Handles;
use super::labels::Label;
use crate::clock;
use crate::element::fields::FieldSpec;
use crate::element::props::Prop;
use field::Field;

/// The text fields, the one that is written in, and what follows from that.
pub(super) struct Fields {
    pub(super) by_node: FxHashMap<usize, Field>,
    pub(super) focused: Option<usize>,
    pub(super) told: Option<Option<usize>>,
    pub(super) abandoned: Option<Signal<bool>>,
    pub(super) summons: bool,
    pub(super) blink_from: Instant,
    pub(super) stale: bool,
    pub(super) revision: u64,
    pub(super) selecting: Option<usize>,
    pub(super) revealing: bool,
    pub(super) covered: f32,
    pub(super) handles: Handles,
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            by_node: FxHashMap::default(),
            focused: None,
            told: Some(None),
            abandoned: None,
            summons: false,
            blink_from: clock::now(),
            stale: false,
            revision: 0,
            selecting: None,
            revealing: false,
            covered: 0.0,
            handles: Handles::default(),
        }
    }
}

impl Index<usize> for Fields {
    type Output = Field;

    fn index(&self, node: usize) -> &Field {
        &self.by_node[&node]
    }
}

impl IndexMut<usize> for Fields {
    fn index_mut(&mut self, node: usize) -> &mut Field {
        self.by_node.get_mut(&node).expect("a field")
    }
}

fn faint(ink: Rgba) -> Rgba {
    let Rgba([red, green, blue, alpha]) = ink;
    Rgba::new(red, green, blue, (u16::from(alpha) * 2 / 5) as u8)
}

impl Host {
    /// Makes a field of a node whose only child is its text, or a scroll element with it inside.
    pub(super) fn add_field(
        &mut self,
        node: usize,
        mut spec: FieldSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let shows = std::mem::replace(&mut spec.shows, Prop::Fixed(String::new()));
        let (text, read) = shows.split(String::new());
        let is_followed = read.is_some();
        bindings.extend(read.map(|read| Binding::Field(node, read)));
        bindings.extend(spec.inks.take().map(|inks| Binding::FieldInk(node, inks)));
        bindings.extend(spec.focused.map(|focused| Binding::Focus(node, focused)));
        let tree = &self.nodes.tree;
        let child = tree.children(node).next().expect("a field has text");
        let inside = self.labels.of_node[child].is_none().then_some(child);
        let words = inside.map_or(Some(child), |inside| tree.children(inside).next());
        let words = words.expect("a field scrolls its text");
        let label = self.labels.of_node[words].and_then(|label| self.labels.all[label].as_ref());
        let layer = label.expect("mounted label").layer;
        let field = Field::new(spec, inside, words, layer);
        self.fields.by_node.insert(node, field);
        if !is_followed {
            self.field_value(node, text);
        }
    }

    pub(super) fn remove_field(&mut self, scene: &mut Scene, node: usize) {
        let Some(field) = self.fields.by_node.remove(&node) else {
            return;
        };
        for marks in [field.selection, field.caret, field.mark] {
            marks.remove(scene, &mut self.boxes.by_quad, field.layer);
        }
        self.fields
            .selecting
            .take_if(|selecting| *selecting == node);
        if self.fields.focused == Some(node) {
            self.leave_field();
            self.fields.abandoned = field.focused;
        }
    }

    /// A field and its text as it is laid out.
    pub(super) fn field_and_label(&self, node: usize) -> Option<(&Field, &Label)> {
        let field = self.fields.by_node.get(&node)?;
        let label = self.labels.of_node[field.words]?;
        Some((field, self.labels.all[label].as_ref()?))
    }

    /// The color of a field's text changed, and with it those of the marks that take after it.
    pub(super) fn field_ink(&mut self, node: usize, ink: Rgba) {
        let field = self.fields.by_node.get_mut(&node);
        if let Some(field) = field.filter(|field| field.ink != ink) {
            field.recolor(ink);
            self.show_field(node);
        }
    }

    /// The value the field edits changed; from outside it replaces the edit in progress.
    pub(super) fn field_value(&mut self, node: usize, text: String) {
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        if field.editing.text != text {
            field.editing.replace_text(text);
            field.settle();
        }
        self.show_field(node);
    }

    fn show_field(&mut self, node: usize) {
        let Some(field) = self.fields.by_node.get(&node) else {
            return;
        };
        let (shown, words) = (field.shown(), field.words);
        let ink = match field.shows_placeholder() {
            true => faint(field.ink),
            false => field.ink,
        };
        self.set_text(words, shown);
        self.set_ink(words, ink);
        self.touch_fields();
    }

    /// Shows the focused field as it was just edited, with its caret on and in sight.
    pub(super) fn show_edited(&mut self, node: usize) {
        self.fields.blink_from = clock::now();
        self.fields.revealing = true;
        self.show_field(node);
    }

    /// Something about the fields or their focus changed.
    pub(super) fn touch_fields(&mut self) {
        self.fields.stale = true;
        self.fields.revision = self.fields.revision.wrapping_add(1);
    }

    #[cfg(test)]
    pub(super) fn rewind_fields(&mut self) {
        let fields = self.fields.by_node.values();
        let insides: Vec<usize> = fields.filter_map(|field| field.inside).collect();
        for inside in insides {
            if let Some(pane) = self.panes.of_node[inside] {
                self.scroll_to(pane, 0.0);
            }
        }
    }
}

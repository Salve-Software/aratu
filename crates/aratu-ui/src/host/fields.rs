//! The mounted text fields.

pub(crate) mod caret;
pub(crate) mod field;
mod focus;
mod form;
pub(crate) mod hooks;
pub(crate) mod order;
mod purpose;
mod return_words;
pub(crate) mod selection;
pub(crate) mod typing;

use std::ops::{Index, IndexMut, Range};
use std::time::Instant;

use aratu_layout::Side;
use aratu_reactive::Signal;
use aratu_scene::{Rgba, Scene};
use aratu_shell::{Autofill, Cx};
use rustc_hash::FxHashMap;

use super::Host;
use super::bindings::{Binding, ColorOf, first_color};
use super::by_node::take_of;
use super::edits::describing::Words;
use super::environment::has_more_contrast;
use super::handles::Handles;
use super::keyboard::KeyboardRequest;
use super::labels::Label;
use super::nodes::NodeRef;
use super::reveal::Reveal;
use crate::clock;
use crate::element::fields::{FieldSpec, Submit, widest_line};
use crate::element::props::Prop;
use field::{Field, FieldColors};
use form::Form;
use hooks::FormHooks;
use selection::Tie;

pub(super) struct Fields {
    pub(super) by_node: FxHashMap<usize, Field>,
    ties: FxHashMap<usize, Tie>,
    pub(super) focused: Option<usize>,
    pub(super) reported: Option<Option<usize>>,
    pub(super) abandoned: Option<Signal<bool>>,
    left: Vec<usize>,
    gone: Vec<(Submit, String)>,
    is_order_known: bool,
    order: u32,
    leads_on: bool,
    purpose: Autofill,
    pub(super) form: Form,
    pub(super) hooks: Option<&'static FormHooks>,
    pub(super) tell: Option<fn(&mut Cx)>,
    pub(super) keyboard_request: Option<KeyboardRequest>,
    pub(super) blink_from: Instant,
    pub(super) stale: bool,
    pub(super) revision: u64,
    pub(super) selecting: Option<usize>,
    pub(super) revealing: Reveal,
    pub(super) revealed: Option<(NodeRef, f32)>,
    pub(super) keyboard_height: f32,
    pub(super) handles: Handles,
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            by_node: FxHashMap::default(),
            ties: FxHashMap::default(),
            focused: None,
            reported: Some(None),
            abandoned: None,
            left: Vec::new(),
            gone: Vec::new(),
            is_order_known: true,
            order: 0,
            leads_on: false,
            purpose: Autofill::Off,
            form: Form::default(),
            hooks: None,
            tell: None,
            keyboard_request: None,
            blink_from: clock::now(),
            stale: false,
            revision: 0,
            selecting: None,
            revealing: Reveal::Nothing,
            revealed: None,
            keyboard_height: 0.0,
            handles: Handles::default(),
        }
    }
}

impl Fields {
    pub(super) fn has_news(&self) -> bool {
        self.ties.len() + self.left.len() + self.gone.len() != 0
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

impl Host {
    pub(super) fn add_field(
        &mut self,
        node: usize,
        mut spec: FieldSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let shows = std::mem::replace(&mut spec.value, Prop::Fixed(String::new()));
        let (text, read) = shows.split(String::new());
        let is_followed = read.is_some();
        bindings.extend(read.map(|read| Binding::Field(node, read)));
        let selection = spec.selection.take();
        bindings.extend(selection.map(|selection| Binding::Selection(node, selection)));
        self.tie_selection(node, selection);
        let (is_revealed, read) = spec
            .revealed
            .take()
            .map_or((false, None), |it| it.split(false));
        bindings.extend(read.map(|read| Binding::Revealed(node, read)));
        bindings.extend(
            spec.reactive_color
                .take()
                .map(|inks| Binding::FieldInk(node, inks)),
        );
        bindings.extend(spec.focused.map(|focused| Binding::Focus(node, focused)));
        let tree = &self.nodes.tree;
        let child = tree.children(node).next().expect("a field has text");
        let inside = self.labels.of_node.get(child).is_none().then_some(child);
        let words = inside.map_or(Some(child), |inside| tree.children(inside).next());
        let words = words.expect("a field scrolls its text");
        let place = self
            .labels
            .of_node
            .get(words)
            .and_then(|label| self.labels.spots[label].place);
        let layer = place.expect("mounted label").layer;
        let (tint, selection) = (spec.tint.take(), spec.selection_color.take());
        let placeholder = spec.placeholder_color.take();
        let colors = FieldColors {
            ink: spec.color.unwrap_or(self.labels.default_color()),
            tint: first_color(node, ColorOf::Tint, tint, bindings),
            placeholder: first_color(node, ColorOf::Placeholder, placeholder, bindings),
            selection: first_color(node, ColorOf::Selection, selection, bindings),
        };
        self.fields.hooks = spec.hooks.or(self.fields.hooks);
        self.fields.tell = Some(spec.tell);
        let mut field = Field::new(spec, colors, inside, words, layer);
        field.revealed = is_revealed;
        self.fields.by_node.insert(node, field);
        self.fields.is_order_known = false;
        if !is_followed {
            self.set_field_value(node, text);
            self.follow_spans(words);
        }
    }

    pub(super) fn show_text_of_field(&mut self, node: usize, inside: usize) {
        let Some(field) = self.fields.by_node.get(&node) else {
            return;
        };
        let (shown, is_hint) = (field.shown_text(), field.shows_hint_in_a_line());
        let has_label = self.labels.of_node.get(inside).is_some();
        let words = (!has_label)
            .then(|| self.nodes.tree.first_child(inside))
            .flatten();
        self.show_words(words.unwrap_or(inside), shown, is_hint);
    }

    fn show_words(&mut self, words: usize, shown: String, is_hint: bool) {
        let max_lines = is_hint.then_some(1);
        if self.max_lines_of(words) == max_lines {
            self.set_text(words, shown);
            return;
        }
        let mut style = self.nodes.tree.style(words);
        style.set(Side::MaxWidth, widest_line(is_hint));
        self.set_layout_style(words, style);
        self.reset_text(words, shown, max_lines);
    }

    // The text in it is new, and what was being written goes on.
    pub(super) fn renew_field(
        &mut self,
        scene: &mut Scene,
        node: usize,
        spec: FieldSpec,
        words: Words,
        bindings: &mut Vec<Binding>,
    ) {
        let Some(before) = self.fields.by_node.remove(&node) else {
            return;
        };
        let before = before.without_marks(scene, &mut self.boxes.by_quad);
        self.remove(scene, words.old);
        let pane = self.pane_inside(node);
        bindings.append(&mut self.mount_draft(scene, pane, words.new, None));
        self.touch(words.new);
        self.add_field(node, spec, bindings);
        if let Some(field) = self.fields.by_node.get_mut(&node) {
            field.go_on_from(before);
        }
        self.show_field(node);
        self.fields.stale = true;
        if self.fields.focused == Some(node) {
            self.fields.revealing = Reveal::Field;
        }
    }

    // The field whose text shows its own parts in this node.
    pub(super) fn field_with(&self, words: usize) -> Option<usize> {
        let mut around = self.ancestors(Some(words));
        around.find(|node| {
            let field = self.fields.by_node.get(node);
            field.is_some_and(|field| field.shows_parts && field.words == words)
        })
    }

    pub(super) fn follow_spans(&mut self, words: usize) {
        let field = self.field_with(words);
        let label = self
            .labels
            .of_node
            .get(words)
            .and_then(|label| self.labels.all[label].as_ref());
        if let (Some(field), Some(label)) = (field, label) {
            let text = label.paragraph.text().to_owned();
            self.set_field_value(field, text);
        }
    }

    pub(super) fn remove_field(&mut self, scene: &mut Scene, node: usize) {
        let Some(field) = take_of(&mut self.fields.by_node, node) else {
            return;
        };
        self.fields.ties.remove(&node);
        self.fields.is_order_known = false;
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
        if let Some(at) = self.fields.left.iter().position(|left| *left == node) {
            self.fields.left.swap_remove(at);
            let blur = field.on_blur.map(|blur| (blur, field.editing.text));
            self.fields.gone.extend(blur);
        }
    }

    pub(super) fn field_and_label(&self, node: usize) -> Option<(&Field, &Label)> {
        let field = self.fields.by_node.get(&node)?;
        let label = self.labels.of_node.get(field.words)?;
        Some((field, self.labels.all[label].as_ref()?))
    }

    pub(super) fn set_field_color(&mut self, node: usize, ink: Rgba) {
        if let Some(field) = self.fields.by_node.get_mut(&node) {
            field.has_own_color = true;
        }
        self.recolor_field(node, ink);
    }

    pub(super) fn recolor_fields_by_default(&mut self, ink: Rgba) {
        let fields = self.fields.by_node.iter();
        let plain = fields.filter(|(_, field)| !field.has_own_color);
        for node in plain.map(|(node, _)| *node).collect::<Vec<_>>() {
            self.recolor_field(node, ink);
        }
    }

    pub(super) fn show_placeholders_again(&mut self) {
        let fields = self.fields.by_node.iter();
        let with_one = fields.filter(|(_, field)| field.shows_placeholder());
        for node in with_one.map(|(node, _)| *node).collect::<Vec<_>>() {
            self.show_field(node);
        }
    }

    fn recolor_field(&mut self, node: usize, ink: Rgba) {
        let field = self.fields.by_node.get_mut(&node);
        if let Some(field) = field.filter(|field| field.colors.ink != ink) {
            field.recolor(FieldColors {
                ink,
                ..field.colors
            });
            self.show_field(node);
        }
    }

    pub(super) fn set_placeholder_color(&mut self, node: usize, color: Rgba) {
        if let Some(field) = self.fields.by_node.get_mut(&node) {
            field.colors.placeholder = Some(color);
            self.show_field(node);
        }
    }

    pub(super) fn set_selection_color(&mut self, node: usize, color: Rgba) {
        if let Some(field) = self.fields.by_node.get_mut(&node) {
            field.recolor(FieldColors {
                selection: Some(color),
                ..field.colors
            });
            self.fields_changed();
        }
    }

    pub(super) fn reveal_password(&mut self, node: usize, is_revealed: bool) {
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        if std::mem::replace(&mut field.revealed, is_revealed) != is_revealed {
            self.fields.revealing = self.fields.revealing.max(Reveal::Caret);
            self.show_field(node);
        }
    }

    pub(super) fn set_field_value(&mut self, node: usize, text: String) {
        self.set_field_parts(node, text, Vec::new());
    }

    pub(super) fn set_field_parts(
        &mut self,
        node: usize,
        text: String,
        objects: Vec<Range<usize>>,
    ) {
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        if field.editing.text == text {
            field.editing.objects = objects;
        } else {
            let tie = self.fields.ties.get(&node);
            let kept = tie.map(|tie| tie.places_to_keep(field));
            field.editing.replace_text(text);
            field.editing.objects = objects;
            field.end_composition();
            if let Some(kept) = kept {
                field.select_nearest(kept);
            }
        }
        self.show_field(node);
    }

    fn show_field(&mut self, node: usize) {
        let Some(field) = self.fields.by_node.get(&node) else {
            return;
        };
        let words = field.words;
        let shown = (!field.shows_parts).then(|| field.shown_text());
        let ink = if field.shows_placeholder() {
            field.colors.placeholder(has_more_contrast())
        } else {
            field.colors.ink
        };
        let is_hint = field.shows_hint_in_a_line();
        if let Some(shown) = shown {
            self.show_words(words, shown, is_hint);
        }
        self.set_text_color(words, ink);
        self.fields_changed();
    }

    pub(super) fn show_edit(&mut self, node: usize) {
        self.fields.blink_from = clock::now();
        self.fields.revealing = self.fields.revealing.max(Reveal::Caret);
        self.show_field(node);
    }

    pub(super) fn fields_changed(&mut self) {
        self.fields.stale = true;
        self.fields.revision = self.fields.revision.wrapping_add(1);
    }

    #[cfg(test)]
    pub(super) fn rewind_fields(&mut self) {
        let fields = self.fields.by_node.values();
        let insides: Vec<usize> = fields.filter_map(|field| field.inside).collect();
        for inside in insides {
            if let Some(pane) = self.panes.of_node.get(inside) {
                self.scroll_to(pane, self.panes[pane].way.axis, 0.0);
            }
        }
    }
}

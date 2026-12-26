//! Focus and caret placement.

use aratu_reactive::Signal;
use aratu_scene::Scene;
use aratu_text::Position;

use super::selection::Tie;
use crate::host::Host;
use crate::host::handles::HandleStyle;
use crate::host::keyboard::KeyboardRequest;

impl Host {
    pub(crate) fn field_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let hit = self.hit_at(scene, x, y)?;
        let node = self.boxes.by_quad.get((hit.layer, hit.quad));
        let mut nodes = self.ancestors(node);
        nodes.find(|node| self.fields.by_node.contains_key(node))
    }

    pub(crate) fn position_under(&self, node: usize, [x, y]: [f32; 2]) -> Position {
        let shown = self.field_and_label(node).zip(self.labels.system.as_ref());
        let Some(((field, label), text)) = shown else {
            return Position::default();
        };
        let pane = self.panes.of_layer.get(field.layer);
        let point = pane.and_then(|pane| self.to_content(pane, [x, y]));
        let [x, y] = point.unwrap_or([x, y]);
        let [left, top] = label.origin;
        let shown = text.position_at(&label.paragraph, x - left, y - top);
        Position {
            byte: field.to_typed(shown.byte),
            ..shown
        }
    }

    pub(crate) fn press_field(
        &mut self,
        scene: &Scene,
        at: [f32; 2],
        presses: u32,
        touch: bool,
    ) -> bool {
        let Some(node) = self.field_at(scene, at[0], at[1]) else {
            return false;
        };
        let at = self.position_under(node, at);
        let by_words = touch && self.fields.handles.style == HandleStyle::Pins;
        let field = &mut self.fields[node];
        field.end_composition();
        if touch && presses == 1 && !field.is_editable() {
            field.editing.place(at.byte, false);
            if self.fields.focused == Some(node) {
                self.leave_field();
            }
            return false;
        }
        match presses {
            2 => {
                let word = field.word_at(at.byte);
                field.editing.select(word);
            }
            3.. => {
                let line = field.editing.line_at(at.byte);
                field.editing.select(line);
            }
            _ => {
                let at = if by_words { field.edge_near(at) } else { at };
                field.editing.place(at.byte, false);
                field.upstream = at.upstream;
            }
        }
        self.fields.focused = Some(node);
        self.show_edit(node);
        true
    }

    pub(crate) fn select_to(&mut self, node: usize, to: Position) {
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        if field.extend(field.editing.anchor, to) {
            self.show_edit(node);
        }
    }

    pub(crate) fn leave_field(&mut self) {
        self.hide_handles();
        if self.fields.focused.take().is_some() {
            self.fields_changed();
        }
    }

    pub(crate) fn request_focus(&mut self, node: usize, wanted: bool) {
        match (wanted, self.fields.focused == Some(node)) {
            (true, false) => self.focus_field(node),
            (false, true) => self.leave_field(),
            _ => {}
        }
        self.fields.reported = None;
    }

    pub(crate) fn changed_focus_signals(&mut self) -> Vec<(Signal<bool>, bool)> {
        if self.fields.reported.replace(self.fields.focused) == Some(self.fields.focused) {
            return Vec::new();
        }
        let left = self.fields.abandoned.take().map(|signal| (signal, false));
        let fields = self.fields.by_node.iter();
        let changes = fields.filter_map(|(node, field)| {
            let signal = field.focused?;
            Some((signal, self.fields.focused == Some(*node)))
        });
        changes.chain(left).collect()
    }

    pub(crate) fn focus_field(&mut self, node: usize) {
        if !self.fields.by_node.contains_key(&node) {
            return;
        }
        self.hide_handles();
        let tie = self.fields.ties.get(&node);
        let is_said = tie.is_some_and(Tie::says_something);
        let field = &mut self.fields[node];
        field.end_composition();
        if !is_said {
            let end = field.editing.text.len();
            field.editing.place(end, false);
        }
        self.fields.focused = Some(node);
        self.request_keyboard(KeyboardRequest::Show);
        self.show_edit(node);
    }

    pub(crate) fn editing_field(&self) -> Option<usize> {
        let focused = self.fields.focused;
        focused.filter(|node| self.fields[*node].is_editable())
    }
}

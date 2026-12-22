//! Which field is written in, and where its caret goes as it is pressed.

use aratu_reactive::Signal;
use aratu_scene::Scene;
use aratu_text::Position;

use crate::host::Host;

impl Host {
    /// The field under a point, if any.
    pub(crate) fn field_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let hit = scene.hit_test(x, y)?;
        let node = self.boxes.by_quad.get(&(hit.layer, hit.quad)).copied();
        let mut nodes = self.ancestors(node);
        nodes.find(|node| self.fields.by_node.contains_key(node))
    }

    /// The place in a field's text nearest to a point of the window.
    pub(crate) fn position_under(&self, node: usize, [x, y]: [f32; 2]) -> Position {
        let Some((field, label)) = self.field_and_label(node) else {
            return Position::default();
        };
        let pane = self.panes.of_layer.get(&field.layer);
        let point = pane.and_then(|pane| self.content_at(*pane, [x, y]));
        let [x, y] = point.unwrap_or([x, y]);
        let [left, top] = label.origin;
        let paragraph = &label.paragraph;
        let shown = paragraph.position_at(&label.content, x - left, y - top);
        Position {
            byte: field.typed_index(shown.byte),
            ..shown
        }
    }

    /// Places a caret, or selects a word or a line; a finger's tap on a read-only field is a tap.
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
        let field = &mut self.fields[node];
        field.settle();
        if touch && presses == 1 && !field.writes() {
            field.editing.place(at.byte, false);
            if self.fields.focused == Some(node) {
                self.leave_field();
            }
            return false;
        }
        match presses {
            2 => {
                let word = field.editing.word_at(at.byte);
                field.editing.select(word);
            }
            3.. => {
                let line = field.editing.line_at(at.byte);
                field.editing.select(line);
            }
            _ => {
                field.editing.place(at.byte, false);
                field.upstream = at.upstream;
            }
        }
        self.fields.focused = Some(node);
        self.show_edited(node);
        true
    }

    /// Takes the end of a selection to a place, as the pointer that began it moves.
    pub(crate) fn select_to(&mut self, node: usize, to: Position) {
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        if field.extend(field.editing.anchor, to) {
            self.show_edited(node);
        }
    }

    pub(crate) fn leave_field(&mut self) {
        self.put_handles_away();
        if self.fields.focused.take().is_some() {
            self.touch_fields();
        }
    }

    /// Has a field focused or not, as its signal says.
    pub(crate) fn want_focus(&mut self, node: usize, wanted: bool) {
        match (wanted, self.fields.focused == Some(node)) {
            (true, false) => self.focus_field(node),
            (false, true) => self.leave_field(),
            _ => {}
        }
        self.fields.told = None;
    }

    /// The signals of the fields with what to say, if another has the focus than was told.
    pub(crate) fn refocused(&mut self) -> Vec<(Signal<bool>, bool)> {
        if self.fields.told.replace(self.fields.focused) == Some(self.fields.focused) {
            return Vec::new();
        }
        let left = self.fields.abandoned.take().map(|signal| (signal, false));
        let fields = self.fields.by_node.iter();
        let told = fields.filter_map(|(node, field)| {
            let signal = field.focused?;
            Some((signal, self.fields.focused == Some(*node)))
        });
        told.chain(left).collect()
    }

    /// Focuses a field with its cursor at the end, as its signal or an assistive technology asks.
    pub(crate) fn focus_field(&mut self, node: usize) {
        if !self.fields.by_node.contains_key(&node) {
            return;
        }
        self.put_handles_away();
        let field = &mut self.fields[node];
        field.settle();
        let end = field.editing.text.len();
        field.editing.place(end, false);
        (self.fields.summons, self.fields.focused) = (field.writes(), Some(node));
        self.show_edited(node);
    }

    /// The focused field, if it takes writing.
    pub(crate) fn writing(&self) -> Option<usize> {
        let focused = self.fields.focused;
        focused.filter(|node| self.fields[*node].writes())
    }
}

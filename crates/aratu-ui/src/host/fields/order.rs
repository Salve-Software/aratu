//! The way from one field to the next, by the return key and by Tab.

use aratu_shell::ReturnKey;

use crate::host::Host;
use crate::host::fields::field::Field;
use crate::host::nodes::ROOT;

impl Host {
    // As they are read, and only those that a person can reach now.
    fn fields_in_order(&self) -> Vec<usize> {
        let mut found = Vec::new();
        if let Some(modal) = self.modal_node() {
            self.collect_fields(modal, &mut found);
        } else {
            self.collect_fields(ROOT, &mut found);
            let over_app = self.overlays.root_node();
            over_app.inspect(|root| self.collect_fields(*root, &mut found));
        }
        found
    }

    fn collect_fields(&self, node: usize, found: &mut Vec<usize>) {
        if !self.is_read(node) {
            return;
        }
        if let Some(field) = self.fields.by_node.get(&node) {
            let is_open = Field::is_editable(field) && !self.is_disabled(node);
            found.extend(is_open.then_some(node));
            return;
        }
        let pane = self.panes.of_node.get(node);
        if let Some(rows) = pane.and_then(|pane| self.panes[pane].rows.as_deref()) {
            let rows = rows.in_order().into_iter();
            return rows.for_each(|(_, row)| self.collect_fields(row, found));
        }
        for child in self.nodes.tree.children(node) {
            self.collect_fields(child, found);
        }
    }

    pub(super) fn field_after_focused(&self) -> Option<usize> {
        let fields = self.fields_in_order();
        let is_focused = |field: &usize| self.fields.focused == Some(*field);
        let at = fields.iter().position(is_focused)?;
        fields.get(at + 1).copied()
    }

    pub(super) fn look_for_next_field(&mut self) {
        if std::mem::replace(&mut self.fields.is_order_known, true) {
            return;
        }
        let leads_on = self.field_after_focused().is_some();
        if std::mem::replace(&mut self.fields.leads_on, leads_on) != leads_on {
            self.fields.revision = self.fields.revision.wrapping_add(1);
        }
    }

    pub(super) fn return_key(&self, field: &Field) -> ReturnKey {
        field.return_key.unwrap_or(if self.fields.leads_on {
            ReturnKey::Next
        } else {
            ReturnKey::Done
        })
    }

    pub(crate) fn end_field(&mut self) {
        match self.field_after_focused() {
            Some(next) => self.focus_field(next),
            None => self.leave_field(),
        }
    }

    pub(super) fn go_by_tab(&mut self, backwards: bool) {
        let mut fields = self.fields_in_order();
        if backwards {
            fields.reverse();
        }
        let is_focused = |field: &usize| self.fields.focused == Some(*field);
        let after = fields.iter().position(is_focused).map_or(0, |at| at + 1);
        let next = fields.get(after).or(fields.first());
        if let Some(next) = next.copied() {
            self.focus_field(next);
            let field = &mut self.fields[next];
            field.editing.select(0..field.editing.text.len());
        }
    }
}

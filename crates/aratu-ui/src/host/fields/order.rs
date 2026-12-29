//! The fields in the order in which they are read: the way from one to the next, and what each is for.

use aratu_shell::{Autofill, ReturnKey};
use rustc_hash::FxHashSet;

use crate::host::Host;
use crate::host::fields::field::Field;
use crate::host::fields::hooks::FormHooks;
use crate::host::fields::purpose::{Described, purposes_on_page};
use crate::host::nodes::ROOT;
use crate::transition::Presence;

#[cfg(test)]
thread_local! {
    pub(crate) static LOOKED_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Host {
    // As they are read, and only those that a person can reach now.
    fn fields_in_order(&self) -> Vec<usize> {
        let (around, mut found) = (self.all_around_fields(), Vec::new());
        if let Some(modal) = self.modal_node() {
            self.collect_fields(modal, &around, &mut found);
        } else {
            self.collect_fields(ROOT, &around, &mut found);
            let over_app = self.overlays.root_node();
            over_app.inspect(|root| self.collect_fields(*root, &around, &mut found));
        }
        found.retain(|field| !self.is_disabled(*field));
        found
    }

    pub(super) fn page_of(&self, field: usize) -> usize {
        let is_page = |node: &usize| {
            let own = self.panes.moved.get(*node);
            let presence = own.and_then(|own| self.panes[own].presence.as_ref());
            matches!(presence, Some(Presence::Screen(_))) || self.is_modal(*node)
        };
        self.ancestors(Some(field)).find(is_page).unwrap_or(ROOT)
    }

    pub(super) fn fields_by_page(&self) -> Vec<(usize, Vec<usize>)> {
        let (around, mut found) = (self.all_around_fields(), Vec::new());
        self.collect_fields(ROOT, &around, &mut found);
        let over_app = self.overlays.root_node();
        over_app.inspect(|root| self.collect_fields(*root, &around, &mut found));
        let mut pages: Vec<(usize, Vec<usize>)> = Vec::new();
        for field in found {
            let page = self.page_of(field);
            match pages.iter_mut().find(|(other, _)| *other == page) {
                Some((_, fields)) => fields.push(field),
                None => pages.push((page, vec![field])),
            }
        }
        pages
    }

    pub(super) fn purposes_of(&self, fields: Vec<usize>) -> Vec<(usize, Autofill)> {
        let described = fields
            .iter()
            .map(|node| Described::from(&self.fields[*node]));
        let purposes = purposes_on_page(&described.collect::<Vec<_>>());
        fields.into_iter().zip(purposes).collect()
    }

    pub(super) fn is_shown(&self, node: usize) -> bool {
        self.is_read(node) && !self.nodes.tree.is_hidden(node)
    }

    // The fields too, so that the rest of a page is not gone through.
    fn all_around_fields(&self) -> FxHashSet<usize> {
        let mut around = FxHashSet::default();
        for field in self.fields.by_node.keys() {
            let mut outward = self.ancestors(Some(*field));
            while outward.next().is_some_and(|node| around.insert(node)) {}
        }
        around
    }

    fn collect_fields(&self, node: usize, around: &FxHashSet<usize>, found: &mut Vec<usize>) {
        if !(around.contains(&node) && self.is_shown(node)) {
            return;
        }
        #[cfg(test)]
        LOOKED_AT.set(LOOKED_AT.get() + 1);
        if let Some(field) = self.fields.by_node.get(&node) {
            found.extend(Field::is_editable(field).then_some(node));
            return;
        }
        let pane = self.panes.of_node.get(node);
        if let Some(rows) = pane.and_then(|pane| self.panes[pane].rows.as_deref()) {
            let rows = rows.in_order().into_iter();
            return rows.for_each(|(_, row)| self.collect_fields(row, around, found));
        }
        for child in self.nodes.tree.children(node) {
            self.collect_fields(child, around, found);
        }
    }

    fn field_after_focused(&self) -> Option<usize> {
        let fields = self.fields_in_order();
        let is_focused = |field: &usize| self.fields.focused == Some(*field);
        let at = fields.iter().position(is_focused)?;
        fields.get(at + 1).copied()
    }

    pub(super) fn purpose_of_focused(&self) -> Autofill {
        let Some(focused) = self.fields.focused else {
            return Autofill::Off;
        };
        let mut pages = self.fields_by_page().into_iter();
        let page = pages.find(|(_, fields)| fields.contains(&focused));
        let purposes = page.map(|(_, fields)| self.purposes_of(fields));
        let mut purposes = purposes.unwrap_or_default().into_iter();
        let found = purposes.find(|(field, _)| *field == focused);
        found.map_or(Autofill::Off, |(_, purpose)| purpose)
    }

    pub(crate) fn look_for_another_next_field(&mut self) {
        self.fields.is_order_known = false;
    }

    pub(super) fn look_for_next_field(&mut self) {
        if std::mem::replace(&mut self.fields.is_order_known, true) {
            return;
        }
        self.fields.order = self.fields.order.wrapping_add(1);
        let purpose = |hooks: &FormHooks| (hooks.purpose)(self);
        let purpose = self.fields.hooks.map_or(Autofill::Off, purpose);
        let now = (self.field_after_focused().is_some(), purpose);
        if now != (self.fields.leads_on, self.fields.purpose) {
            (self.fields.leads_on, self.fields.purpose) = now;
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

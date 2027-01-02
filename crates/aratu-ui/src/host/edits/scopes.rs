//! The scopes of what nodes read: one for what an element reads for itself, which ends when it is
//! described again, and one for what is inside of it, which ends with it. What `show`, `each` and the
//! lists there make has scopes of its own, inside of that one.

use aratu_reactive::{Scope, scope, unowned};

use crate::host::Host;
use crate::host::bindings::Binding;
use crate::host::nodes::ROOT;

use super::describing::Renewal;

impl Host {
    pub(super) fn holder_of(&self, node: usize) -> Option<usize> {
        let mut at = node;
        while !self.drafts.is_by_hand(at) {
            let owner = self.overlays.owner(at);
            let around = owner.or_else(|| self.nodes.tree.parent(at))?;
            if self.is_made_by(at, around) {
                return None;
            }
            at = around;
        }
        Some(at)
    }

    fn is_made_by(&self, node: usize, around: usize) -> bool {
        self.panes.of_node.get(around).is_some_and(|pane| {
            let pane = &self.panes[pane];
            let is_of_list = (pane.rows.as_ref()).is_some_and(|rows| rows.spacer == node);
            let is_item = (pane.keyed.as_ref()).is_some_and(|keyed| !keyed.is_static(node));
            is_of_list || is_item || pane.region.is_some()
        })
    }

    pub(super) fn node_of(&self, binding: &Binding) -> usize {
        let of_pane = || binding.pane().map_or(ROOT, |pane| self.content_node(pane));
        binding.node().unwrap_or_else(of_pane)
    }

    pub(crate) fn new_scope(&self) -> Scope {
        let make = || scope(|| ()).0;
        let app = self.edits.app;
        app.map_or_else(|| unowned(make), |app| app.run(make))
    }

    pub(super) fn scope_of(&mut self, holder: usize) -> Scope {
        if let Some(scope) = self.edits.scopes.get(&holder) {
            return *scope;
        }
        let new = self.new_scope();
        self.edits.scopes.insert(holder, new);
        new
    }

    pub(super) fn own_scope(&mut self, node: usize) -> Scope {
        if let Some(scope) = self.edits.own_scopes.get(&node) {
            return *scope;
        }
        let new = self.new_scope();
        self.edits.own_scopes.insert(node, new);
        self.edits.has_nodes = true;
        new
    }

    pub(super) fn by_scope(&mut self, bindings: Vec<Binding>) -> Vec<(Scope, Vec<Binding>)> {
        let mut by_scope: Vec<(Scope, Vec<Binding>)> = Vec::new();
        for binding in bindings {
            let by_hand = self.scope_by_hand(&binding);
            let scope = by_hand.unwrap_or_else(|| self.own_scope(self.node_of(&binding)));
            let last = by_scope.last_mut();
            match last.filter(|(last, _)| last.id() == scope.id()) {
                Some((_, bindings)) => bindings.push(binding),
                None => by_scope.push((scope, vec![binding])),
            }
        }
        by_scope
    }

    // What the elements that are new, or described again, read for their size.
    pub(super) fn take_sizes(&mut self) -> Vec<(Scope, Vec<Binding>)> {
        if !std::mem::take(&mut self.edits.has_new_sizes) {
            return Vec::new();
        }
        let is_in_place = |host: &Self, node: usize| {
            let holder = host.holder_of(node);
            holder.is_some_and(|holder| host.is_attached(holder))
        };
        let with_parts = self.drafts.with_parts();
        let with_parts =
            with_parts.filter(|node| is_in_place(self, *node) && !self.is_in_a_field(*node));
        let with_parts: Vec<usize> = with_parts.collect();
        let mut sizes = Vec::new();
        for node in with_parts {
            if let Some(parts) = self.drafts.take_parts(node) {
                self.show_parts(node, *parts, &mut sizes);
            }
        }
        let mut waiting = self.drafts.swap_bindings(Vec::new());
        let decides = |(node, binding): &mut (usize, Binding)| {
            binding.decides_size() && is_in_place(self, *node)
        };
        let read = waiting.extract_if(.., decides).map(|(_, binding)| binding);
        sizes.extend(read);
        self.drafts.swap_bindings(waiting);
        let renewals = self.edits.renewals.values_mut();
        sizes.extend(renewals.flat_map(Renewal::take_sizes));
        self.by_scope(sizes)
    }

    fn is_in_a_field(&self, node: usize) -> bool {
        let around = self.nodes.tree.parent(node);
        around.is_some_and(|around| self.is_field(around))
    }

    pub(crate) fn own_by_hand(&mut self, node: usize, pane: usize) {
        if let Some(holder) = self.holder_of(node) {
            self.panes[pane].owner = Some(self.scope_of(holder));
        }
    }
}

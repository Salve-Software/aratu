//! The scopes of what nodes read: one for what an element reads for itself, which ends when it is
//! described again, and one for what is inside of it, which ends with it, as what `show`, `each` and
//! the lists there make.

use aratu_reactive::{Scope, scope, unowned};

use crate::host::Host;
use crate::host::bindings::Binding;
use crate::host::nodes::ROOT;

impl Host {
    pub(super) fn holder_of(&self, node: usize) -> Option<usize> {
        let mut around = self.ancestors(Some(node));
        around.find(|node| self.drafts.is_by_hand(*node))
    }

    pub(super) fn node_of(&self, binding: &Binding) -> usize {
        let of_pane = || binding.pane().map_or(ROOT, |pane| self.content_node(pane));
        binding.node().unwrap_or_else(of_pane)
    }

    fn new_scope(&self) -> Scope {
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
        new
    }

    pub(crate) fn owner_by_hand(&mut self, node: usize) -> Option<Scope> {
        let holder = self.holder_of(node)?;
        Some(self.scope_of(holder))
    }
}

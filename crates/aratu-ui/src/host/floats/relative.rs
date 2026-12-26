//! What is relative floats once an element before it, in the same parent, may cover it.

use crate::host::Host;

impl Host {
    pub(crate) fn raise_relative_children(&mut self, parent: usize) {
        let mut has_covers = false;
        let mut next = self.nodes.tree.first_child(parent);
        while let Some(child) = next {
            next = self.nodes.tree.next_sibling(child);
            let is_raised = has_covers && self.nodes.tree.is_relative(child);
            if is_raised != self.drafts.is_raised(child) {
                self.drafts.raise(child, is_raised);
                if !self.drafts.is_waiting(child) {
                    self.edits.float_later(self.node_ref(child));
                }
            }
            has_covers |= self.covers_the_next(child);
        }
        self.drafts.set_has_covers(parent, has_covers);
    }

    fn covers_the_next(&self, node: usize) -> bool {
        self.nodes.tree.may_cover(node) && !self.masks.holds(node)
    }

    // One that comes into a list, whose order is looked at once all of them are there.
    pub(crate) fn raise_newcomer(&mut self, parent: usize, child: usize) {
        let has_covers = self.drafts.has_covers(parent);
        let is_raised = has_covers && self.nodes.tree.is_relative(child);
        self.drafts.raise(child, is_raised);
        let may_cover = self.nodes.tree.may_cover(child);
        self.drafts.set_has_covers(parent, has_covers || may_cover);
    }

    // What `show` shows is painted as if it was in its place.
    pub(crate) fn raise_shown(&mut self, wrapper: usize, child: usize) {
        let tree = &self.nodes.tree;
        let parent = tree.parent(wrapper).filter(|_| tree.is_relative(child));
        let Some(parent) = parent.filter(|parent| self.drafts.has_covers(*parent)) else {
            return;
        };
        let mut before = tree.children(parent).take_while(|other| *other != wrapper);
        let is_raised = before.any(|other| self.covers_the_next(other));
        self.drafts.raise(child, is_raised);
    }
}

//! The mask of an element, put and taken out by hand.

use crate::element::blank;
use crate::host::Host;
use crate::host::masks::style_of_shape;
use crate::host::nodes::NodeRef;

impl Host {
    pub(super) fn mask(&mut self, target: NodeRef, mask: Option<NodeRef>) {
        let is_gone = |host: &Self, node: NodeRef| host.live(node).is_none();
        if is_gone(self, target) || mask.is_some_and(|mask| is_gone(self, mask)) {
            return;
        }
        let node = target.node;
        assert!(
            self.labels.of_node.get(node).is_none() && !self.is_field(node),
            "a text has no mask of its own: put it in a row or a column"
        );
        if let Some(before) = self.shape_in(node) {
            if mask.is_some_and(|mask| self.nodes.tree.first_child(before) == Some(mask.node)) {
                return;
            }
            self.take_out_shape(before);
        }
        if let Some(mask) = mask {
            let mut element = blank();
            element.layout = style_of_shape();
            let shape = self.add_draft(&mut element, None);
            self.hold_shape(shape);
            let shape = self.node_ref(shape);
            self.put_in(node, shape, self.nodes.tree.first_child(node));
            self.put(shape, mask, None);
        }
    }

    // What others hold in it waits aside, to be put again or removed.
    fn take_out_shape(&mut self, shape: usize) {
        for held in self.held_in(shape) {
            self.nodes.tree.detach(held);
            if !self.drafts.is_waiting(held) {
                self.edits.carried.push(self.node_ref(held));
            }
        }
        self.take_out(self.node_ref(shape));
    }

    // An element whose mask left for good or for another place is whole again.
    pub(super) fn take_out_if_empty_shape(&mut self, node: usize) {
        if self.masks.holds(node) && self.nodes.tree.first_child(node).is_none() {
            self.take_out(self.node_ref(node));
        }
    }
}

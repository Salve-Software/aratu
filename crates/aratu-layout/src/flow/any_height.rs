//! Columns in which all is in the same place whatever their height, as in a page that scrolls. They are
//! not laid out again when only their height changes.

use super::Flow;
use crate::style::{Axis, Justify};
use crate::tree::{NONE, Node};

impl Flow<'_> {
    #[inline(never)]
    pub(super) fn holds_at_any_height(&mut self, node: usize) -> bool {
        if self.nodes[node].laid_in[1] == Node::ANY_HEIGHT {
            return true;
        }
        let holds = self.is_the_same_at_any_height(node);
        if holds {
            self.nodes[node].laid_in[1] = Node::ANY_HEIGHT;
        }
        holds
    }

    fn is_the_same_at_any_height(&self, node: usize) -> bool {
        let style = self.style(node);
        let goes_down = style.direction == Axis::Vertical && !style.reversed && !style.wraps;
        if !goes_down || style.justify != Justify::Start || self.styles.has_gap_fractions(node) {
            return false;
        }
        let mut next = self.nodes[node].first;
        while next != NONE {
            if self.style(next as usize).goes_by_height_of(style) {
                return false;
            }
            next = self.nodes[next as usize].next;
        }
        true
    }
}

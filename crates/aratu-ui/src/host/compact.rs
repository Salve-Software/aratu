//! Slots of nodes and labels given back once most are free, as after a large screen left.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use taffy::prelude::TaffyTree;

use super::Host;
use super::light::Thing;

/// Nodes freed since the slots were last given back from which they are again, if most are free.
const MANY_FREE: usize = 1_024;
/// How long most slots stay free before they are given back, for churn not to pay for it.
const SPARSE_FOR: Duration = Duration::from_secs(1);

impl Host {
    /// Gives the slots back once most have been free for a while; notes when they became so.
    pub(super) fn compact_if_due(&mut self, now: Instant) {
        if !self.is_sparse() {
            self.sparse_since = None;
            return;
        }
        let since = *self.sparse_since.get_or_insert_with(|| {
            self.free_nodes.sort_unstable_by_key(|node| Reverse(*node));
            self.free_labels
                .sort_unstable_by_key(|label| Reverse(*label));
            now
        });
        if now >= since + SPARSE_FOR {
            self.compact();
        }
    }

    /// When most slots will have been free for long enough to be given back.
    pub(super) fn compact_due(&self) -> Option<Instant> {
        self.sparse_since.map(|since| since + SPARSE_FOR)
    }

    /// Whether most node slots are free, with enough freed since they were last given back, and
    /// no finger holds what may be gone.
    fn is_sparse(&self) -> bool {
        let free = self.free_nodes.len();
        let held = !self.fingers.is_empty() || self.pinch.is_some();
        !held && self.freed >= MANY_FREE && free > 2 * (self.layout_nodes.len() - free)
    }

    /// Drops the slots past the last node and label in use, and the layout tree's vacant ones.
    fn compact(&mut self) {
        self.freed = 0;
        self.sparse_since = None;
        let vacant = vacancies(self.layout_nodes.len(), &self.free_nodes);
        let end = past_last_in_use(&vacant);
        if let Some(gone) = self.generations[end..].iter().copied().max() {
            self.generation_floor = self.generation_floor.max(gone.wrapping_add(1));
        }
        self.rebuild_tree(&vacant[..end]);
        cut(&mut self.layout_nodes, end);
        cut(&mut self.parents, end);
        cut(&mut self.first_child, end);
        cut(&mut self.next_sibling, end);
        cut(&mut self.frames, end);
        cut(&mut self.lifts, end);
        cut(&mut self.touched, end);
        cut(&mut self.resized, end);
        cut(&mut self.styles, end);
        cut(&mut self.quads, end);
        cut(&mut self.label_of, end);
        cut(&mut self.picture_of, end);
        cut(&mut self.pane_of, end);
        cut(&mut self.moved_of, end);
        cut(&mut self.generations, end);
        self.free_nodes.retain(|node| *node < end);
        self.free_nodes.shrink_to_fit();
        let labels = past_last_in_use(&vacancies(self.labels.len(), &self.free_labels));
        cut(&mut self.labels, labels);
        self.free_labels.retain(|label| *label < labels);
        self.free_labels.shrink_to_fit();
        self.forget_past(end, labels);
        self.layout_dirty = true;
    }

    /// Drops what still names a node or a label past the ones kept: all of them are gone.
    fn forget_past(&mut self, nodes: usize, labels: usize) {
        let kept = |thing: &Thing| match *thing {
            Thing::Text(label) => label < labels,
            Thing::Image(node) => node < nodes,
        };
        self.restyled.retain(|node| *node < nodes);
        self.retrimmed.retain(|node| *node < nodes);
        self.reimaged.retain(|node| *node < nodes);
        self.renewed.retain(|node| *node < nodes);
        self.recolored.retain(|label| *label < labels);
        self.unlit.retain(kept);
        for pane in &mut self.panes {
            pane.holds.retain(kept);
        }
    }

    /// A layout tree of the nodes in use alone, each with its style, its measure and its children.
    fn rebuild_tree(&mut self, vacant: &[bool]) {
        let old = &self.tree;
        let in_use = (0..vacant.len()).filter(|node| !vacant[*node]);
        let mut made = Vec::with_capacity(vacant.len());
        let mut fresh = HashMap::with_capacity(vacant.len());
        let mut tree = TaffyTree::with_capacity(vacant.len());
        tree.disable_rounding();
        for node in in_use {
            let id = self.layout_nodes[node];
            let style = old.style(id).expect("a node of this tree").clone();
            let new = match old.get_node_context(id) {
                Some(context) => tree.new_leaf_with_context(style, *context),
                None => tree.new_leaf(style),
            };
            let new = new.expect("room for a node");
            fresh.insert(id, new);
            made.push((node, id, new));
        }
        for &(node, id, new) in &made {
            let children = old.children(id).expect("a node of this tree");
            let children: Vec<_> = children
                .iter()
                .filter_map(|child| fresh.get(child))
                .copied()
                .collect();
            tree.set_children(new, &children)
                .expect("nodes of the new tree");
            self.layout_nodes[node] = new;
        }
        self.tree = tree;
    }
}

/// Which slots are free.
fn vacancies(len: usize, free: &[usize]) -> Vec<bool> {
    let mut vacant = vec![false; len];
    for slot in free {
        vacant[*slot] = true;
    }
    vacant
}

/// One past the last slot in use.
fn past_last_in_use(vacant: &[bool]) -> usize {
    vacant
        .iter()
        .rposition(|free| !free)
        .map_or(0, |last| last + 1)
}

/// Keeps the first `end` slots of a column, and only the room they take.
fn cut<T>(column: &mut Vec<T>, end: usize) {
    column.truncate(end);
    column.shrink_to_fit();
}

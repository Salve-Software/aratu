//! Frees the slots of nodes, labels and panes when most of them are unused.

use std::time::{Duration, Instant};

use super::Host;
use super::culling::CulledItem;

const MIN_FREED_SLOTS: usize = 1_024;
const SPARSE_DELAY: Duration = Duration::from_secs(1);

impl Host {
    pub(super) fn compact_if_due(&mut self, now: Instant) {
        if !self.is_sparse() {
            self.nodes.sparse_since = None;
            return;
        }
        let since = *self.nodes.sparse_since.get_or_insert_with(|| {
            sort_free_slots(self.labels.all.len(), &mut self.labels.free);
            self.panes.sort_free_slots();
            now
        });
        if now >= since + SPARSE_DELAY {
            self.compact();
        }
    }

    pub(super) fn compact_due(&self) -> Option<Instant> {
        self.nodes.sparse_since.map(|since| since + SPARSE_DELAY)
    }

    fn is_sparse(&self) -> bool {
        let free = self.nodes.free.len();
        let held = !self.pointers.fingers.is_empty() || self.pointers.pinch.is_some();
        !held && self.nodes.freed_count >= MIN_FREED_SLOTS && free > 2 * (self.nodes.count - free)
    }

    fn compact(&mut self) {
        self.nodes.freed_count = 0;
        self.nodes.sparse_since = None;
        let mut used = (0..self.nodes.count).rev();
        let last = used.find(|node| !self.nodes.free.contains(*node));
        let end = last.map_or(0, |last| last + 1);
        if let Some(gone) = self.nodes.generations[end..].iter().copied().max() {
            self.nodes.floor = self.nodes.floor.max(gone.wrapping_add(1));
        }
        self.nodes.count = end;
        self.nodes.tree.truncate(end);
        truncate(&mut self.nodes.frames, end);
        truncate(&mut self.nodes.lifts, end);
        truncate(&mut self.nodes.noted, end);
        truncate(&mut self.nodes.touched, end);
        truncate(&mut self.nodes.reach, end);
        truncate(&mut self.boxes.styles, end);
        truncate(&mut self.boxes.quads, end);
        self.boxes.by_quad.give_back();
        self.boxes.decorations.truncate(end);
        self.drafts.truncate(end);
        self.labels.of_node.truncate(end);
        self.pictures.of_node.truncate(end);
        self.mirror.truncate(end);
        self.panes.of_node.truncate(end);
        self.panes.moved.truncate(end);
        truncate(&mut self.nodes.generations, end);
        truncate(&mut self.nodes.sources, end);
        self.nodes.free.truncate(end);
        let labels = used_len(&vacant_slots(self.labels.all.len(), &self.labels.free));
        truncate(&mut self.labels.all, labels);
        truncate(&mut self.labels.spots, labels);
        self.labels.free.retain(|label| *label < labels);
        self.labels.free.shrink_to_fit();
        self.forget_slots_past(end, labels);
        let panes = self.panes.give_back_slots();
        self.forget_panes_past(panes);
        self.pending.layout = true;
    }

    fn forget_slots_past(&mut self, nodes: usize, labels: usize) {
        let kept = |thing: CulledItem| match thing {
            CulledItem::Text(label) => label < labels,
            CulledItem::Image(node) => node < nodes,
        };
        self.boxes.changed_styles.retain(|node| *node < nodes);
        self.boxes.changed_decorations.retain(|node| *node < nodes);
        self.pictures.changed.retain(|node| *node < nodes);
        self.lists.renewed.retain(|row| row.node < nodes);
        self.labels.recolored.retain(|label| *label < labels);
        self.pending.unculled.retain(|thing| kept(*thing));
        for pane in &mut self.panes.all {
            pane.culled_items.retain(|held| kept((*held).into()));
        }
    }

    // One may have closed after it was noted that something is due in it.
    fn forget_panes_past(&mut self, panes: usize) {
        self.motions.truncate(panes);
        self.floats.forget_changes_past(panes);
        self.lists.rekeyed.retain(|pane| *pane < panes);
        self.lists.anchored.retain(|pane| *pane < panes);
        self.lists.searching.retain(|pane| *pane < panes);
    }
}

pub(super) fn vacant_slots(len: usize, free: &[usize]) -> Vec<bool> {
    let mut vacant = vec![false; len];
    for slot in free {
        vacant[*slot] = true;
    }
    vacant
}

pub(super) fn sort_free_slots(len: usize, free: &mut Vec<usize>) {
    let vacant = vacant_slots(len, free);
    free.clear();
    free.extend((0..len).rev().filter(|slot| vacant[*slot]));
}

pub(super) fn used_len(vacant: &[bool]) -> usize {
    vacant
        .iter()
        .rposition(|free| !free)
        .map_or(0, |last| last + 1)
}

pub(super) fn truncate<T>(column: &mut Vec<T>, end: usize) {
    column.truncate(end);
    column.shrink_to_fit();
}

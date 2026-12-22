//! Frees node and label slots when most of them are unused.

use std::time::{Duration, Instant};

use super::light::Thing;
use super::{Host, with};

const MANY_FREE: usize = 1_024;
const SPARSE_FOR: Duration = Duration::from_secs(1);

impl Host {
    pub(super) fn compact_if_due(&mut self, now: Instant) {
        if !self.is_sparse() {
            self.nodes.sparse_since = None;
            return;
        }
        let since = *self.nodes.sparse_since.get_or_insert_with(|| {
            last_to_first(self.nodes.frames.len(), &mut self.nodes.free);
            last_to_first(self.labels.all.len(), &mut self.labels.free);
            now
        });
        if now >= since + SPARSE_FOR {
            self.compact();
        }
    }

    pub(super) fn compact_due(&self) -> Option<Instant> {
        self.nodes.sparse_since.map(|since| since + SPARSE_FOR)
    }

    fn is_sparse(&self) -> bool {
        let free = self.nodes.free.len();
        let held = !self.pointers.fingers.is_empty() || self.pointers.pinch.is_some();
        !held && self.nodes.freed >= MANY_FREE && free > 2 * (self.nodes.frames.len() - free)
    }

    fn compact(&mut self) {
        self.nodes.freed = 0;
        self.nodes.sparse_since = None;
        let end = past_last_in_use(&vacancies(self.nodes.frames.len(), &self.nodes.free));
        if let Some(gone) = self.nodes.generations[end..].iter().copied().max() {
            self.nodes.floor = self.nodes.floor.max(gone.wrapping_add(1));
        }
        self.nodes.tree.truncate(end);
        cut(&mut self.nodes.frames, end);
        cut(&mut self.nodes.lifts, end);
        cut(&mut self.nodes.noted, end);
        cut(&mut self.nodes.touched, end);
        cut(&mut self.nodes.resized, end);
        cut(&mut self.boxes.styles, end);
        cut(&mut self.boxes.quads, end);
        cut(&mut self.labels.of_node, end);
        cut(&mut self.pictures.of_node, end);
        cut(&mut self.panes.of_node, end);
        cut(&mut self.panes.moved, end);
        cut(&mut self.nodes.generations, end);
        self.nodes.free.retain(|node| *node < end);
        self.nodes.free.shrink_to_fit();
        let labels = past_last_in_use(&vacancies(self.labels.all.len(), &self.labels.free));
        cut(&mut self.labels.all, labels);
        self.labels.free.retain(|label| *label < labels);
        self.labels.free.shrink_to_fit();
        self.forget_past(end, labels);
        self.due.layout = true;
    }

    fn forget_past(&mut self, nodes: usize, labels: usize) {
        let kept = |thing: Thing| match thing {
            Thing::Text(label) => label < labels,
            Thing::Image(node) => node < nodes,
        };
        self.boxes.restyled.retain(|node| *node < nodes);
        self.boxes.retrimmed.retain(|node| *node < nodes);
        self.pictures.changed.retain(|node| *node < nodes);
        self.lists.renewed.retain(|node| *node < nodes);
        self.labels.recolored.retain(|label| *label < labels);
        self.due.unlit.retain(|thing| kept(*thing));
        for pane in &mut self.panes.all {
            pane.holds.retain(|held| kept((*held).into()));
        }
    }
}

fn vacancies(len: usize, free: &[usize]) -> Vec<bool> {
    let mut vacant = vec![false; len];
    for slot in free {
        vacant[*slot] = true;
    }
    vacant
}

fn last_to_first(len: usize, free: &mut Vec<usize>) {
    let vacant = vacancies(len, free);
    free.clear();
    free.extend((0..len).rev().filter(|slot| vacant[*slot]));
}

fn past_last_in_use(vacant: &[bool]) -> usize {
    vacant
        .iter()
        .rposition(|free| !free)
        .map_or(0, |last| last + 1)
}

fn cut<T>(column: &mut Vec<T>, end: usize) {
    column.truncate(end);
    column.shrink_to_fit();
}

pub(crate) fn compact_due() -> Option<Instant> {
    with(|host| host.compact_due())
}

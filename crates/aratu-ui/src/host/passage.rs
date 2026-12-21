//! Content that was let go, on its way out.

use aratu_reactive::Scope;
use aratu_scene::Scene;

use super::{Host, Wanted};

/// Content no longer in the layout, drawn where it was in its container until it is `over`.
pub(super) struct Departing {
    node: usize,
    scope: Scope,
    place: [f32; 2],
    over: bool,
}

impl Host {
    /// Lets content go: at once, or once its way out is over when somebody can see it.
    pub(super) fn part_with(
        &mut self,
        scene: &mut Scene,
        (node, scope): (usize, Scope),
        container: usize,
        wanted: &mut Vec<Wanted>,
    ) {
        let frame = self.frames[node];
        let seen = frame.w > 0.0 && frame.h > 0.0 && self.is_in_sight(node, frame);
        let Some(passage) = self.passages.remove(&node).filter(|_| seen) else {
            self.remove(scene, node);
            wanted.push(Wanted::Leave(scope));
            return;
        };
        let inside = self.frames[container];
        self.departing.push(Departing {
            node,
            scope,
            place: [frame.x - inside.x, frame.y - inside.y],
            over: false,
        });
        self.parents[node] = Some(container);
        self.silence(scene, node);
        wanted.push(Wanted::Depart(passage, node));
    }

    /// Has what is in content that leaves take no more touches, and no more text.
    fn silence(&mut self, scene: &mut Scene, root: usize) {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            let mut next = self.first_child[node];
            while let Some(child) = next {
                pending.push(child);
                next = self.next_sibling[child];
            }
            self.taps.remove(&node);
            self.holds.remove(&node);
            self.doubles.remove(&node);
            self.pans.remove(&node);
            self.pinches.remove(&node);
            if self.focused == Some(node) {
                self.leave_field();
            }
        }
        let mut within = vec![false; self.panes.len()];
        for &pane in &self.pane_order {
            let own = self.moved_of[root] == Some(pane);
            within[pane] = own || (pane != 0 && within[self.panes[pane].parent]);
            if within[pane] {
                self.panes[pane].departing = true;
                for layer in self.panes[pane].layers.iter() {
                    scene[layer].set_hit_testable(false);
                }
            }
        }
    }

    /// The way out of some content is over: the next flush takes it away.
    pub(super) fn depart(&mut self, node: usize) {
        for departing in &mut self.departing {
            departing.over |= departing.node == node;
        }
        self.regions_dirty = true;
    }

    /// Takes away the content whose way out is over, and any whose container went before it.
    pub(super) fn clear_departed(&mut self, scene: &mut Scene, wanted: &mut Vec<Wanted>) {
        while let Some(at) = self.departing.iter().position(|departing| {
            let container = self.parents[departing.node];
            departing.over || container.is_none_or(|container| self.parents_free(container))
        }) {
            let departing = self.departing.swap_remove(at);
            self.remove(scene, departing.node);
            wanted.push(Wanted::Leave(departing.scope));
        }
    }

    /// Where content that leaves stays in its container; `None` for what is still in the layout.
    pub(super) fn departing_place(&self, node: usize) -> Option<[f32; 2]> {
        let mut departing = self.departing.iter();
        departing.find(|one| one.node == node).map(|one| one.place)
    }

    pub(super) fn departing_nodes(&self) -> impl Iterator<Item = usize> + '_ {
        self.departing.iter().map(|departing| departing.node)
    }
}

//! Content that was let go, on its way out.

use aratu_reactive::Scope;
use aratu_scene::Scene;
use rustc_hash::FxHashMap;

use super::Host;
use super::ending::Sprung;
use super::nodes::NodeRef;
use super::regions::Wanted;
use super::shift::{Aside, Shifting};
use crate::transition::Passage;

/// Content no longer in the layout, drawn where it was in its container until it is `over`.
pub(super) struct Departing {
    node: usize,
    scope: Scope,
    container: NodeRef,
    place: [f32; 2],
    over: bool,
}

/// What is on its way in, out, or to another place.
#[derive(Default)]
pub(super) struct Passing {
    pub(super) passages: FxHashMap<usize, Passage>,
    pub(super) departing: Vec<Departing>,
    pub(super) coming: Vec<Passage>,
    pub(super) shifts: FxHashMap<usize, Shifting>,
    pub(super) shifted: Vec<Aside>,
    pub(super) sprung: Vec<Sprung>,
    pub(super) still: bool,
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
        let frame = self.nodes.frames[node];
        let seen = frame.w > 0.0 && frame.h > 0.0 && self.is_in_sight(node, frame);
        let Some(passage) = self.passing.passages.remove(&node).filter(|_| seen) else {
            self.remove(scene, node);
            wanted.push(Wanted::Leave(scope));
            return;
        };
        let inside = self.nodes.frames[container];
        self.nodes.tree.detach(node);
        self.nodes.lifts[node] = 0.0;
        self.forget_place(node);
        self.passing.departing.push(Departing {
            node,
            scope,
            container: self.node_ref(container),
            place: [frame.x - inside.x, frame.y - inside.y],
            over: false,
        });
        self.silence(scene, node);
        wanted.push(Wanted::Depart(passage, node));
    }

    /// Has content that leaves go so far down in its container, as what was around it did.
    pub(super) fn carry_departing(&mut self, node: usize, by: f32) {
        let mut departing = self.passing.departing.iter_mut();
        if let Some(departing) = departing.find(|departing| departing.node == node) {
            departing.place[1] += by;
        }
    }

    /// Has what is in content that leaves take no more touches, and no more text.
    fn silence(&mut self, scene: &mut Scene, root: usize) {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            pending.extend(self.nodes.tree.children(node));
            self.listeners.taps.remove(&node);
            self.listeners.holds.remove(&node);
            self.listeners.doubles.remove(&node);
            self.listeners.pans.remove(&node);
            self.listeners.pinches.remove(&node);
            if self.fields.focused == Some(node) {
                self.leave_field();
            }
        }
        let mut within = vec![false; self.panes.all.len()];
        for &pane in &self.panes.order {
            let own = self.panes.moved[root] == Some(pane);
            within[pane] = own || (pane != 0 && within[self.panes[pane].parent]);
            if within[pane] {
                self.panes.all[pane].departing = true;
                for (layer, _) in self.panes[pane].placed() {
                    scene[layer].set_hit_testable(false);
                }
            }
        }
    }

    /// The way out of some content is over: the next flush takes it away.
    pub(super) fn depart(&mut self, node: usize) {
        for departing in &mut self.passing.departing {
            departing.over |= departing.node == node;
        }
        self.due.regions = true;
    }

    /// Takes away the content whose way out is over, and any whose container went before it.
    pub(super) fn clear_departed(&mut self, scene: &mut Scene, wanted: &mut Vec<Wanted>) {
        while let Some(at) = self
            .passing
            .departing
            .iter()
            .position(|departing| departing.over || !self.holds(departing.container))
        {
            let departing = self.passing.departing.swap_remove(at);
            self.remove(scene, departing.node);
            wanted.push(Wanted::Leave(departing.scope));
        }
    }

    /// What content that leaves was in, and where it stays there; `None` if it does not leave.
    pub(super) fn departing_from(&self, node: usize) -> Option<(usize, [f32; 2])> {
        let mut departing = self.passing.departing.iter();
        let one = departing.find(|one| one.node == node)?;
        Some((one.container.node, one.place))
    }

    pub(super) fn departing_nodes(&self) -> impl Iterator<Item = usize> + '_ {
        self.passing
            .departing
            .iter()
            .map(|departing| departing.node)
    }
}

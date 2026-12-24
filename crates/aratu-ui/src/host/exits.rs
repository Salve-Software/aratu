//! Content that was removed and is still animating out.

use aratu_reactive::Scope;
use aratu_scene::Scene;
use rustc_hash::FxHashMap;

use super::dynamic::DeferredWork;
use super::end_lag::SpringingContent;
use super::layout_animation::{AnimatedLayout, SpringStart};
use super::nodes::NodeRef;
use super::{Host, with};
use crate::animation::{spring, spring_then};
use crate::transition::TransitionState;

pub(super) struct ExitingContent {
    node: usize,
    scope: Scope,
    container: NodeRef,
    place: [f32; 2],
    over: bool,
}

#[derive(Default)]
pub(super) struct Exits {
    pub(super) transitions: FxHashMap<usize, TransitionState>,
    pub(super) departing: Vec<ExitingContent>,
    pub(super) entering: Vec<TransitionState>,
    pub(super) leaving: Vec<(TransitionState, usize)>,
    pub(super) layout_animations: FxHashMap<usize, AnimatedLayout>,
    pub(super) moved: Vec<SpringStart>,
    pub(super) sprung: Vec<SpringingContent>,
    pub(super) still: bool,
}

impl Host {
    pub(super) fn remove_or_exit(
        &mut self,
        scene: &mut Scene,
        (node, scope): (usize, Scope),
        container: usize,
        wanted: &mut Vec<DeferredWork>,
    ) {
        let frame = self.nodes.frames[node];
        let seen = frame.w > 0.0 && frame.h > 0.0 && self.is_in_sight(node, frame);
        let Some(passage) = self.exits.transitions.remove(&node).filter(|_| seen) else {
            self.remove(scene, node);
            wanted.push(DeferredWork::Dispose(scope));
            return;
        };
        let inside = self.nodes.frames[container];
        self.nodes.tree.detach(node);
        self.nodes.lifts[node] = 0.0;
        self.reset_layout_animation(node);
        self.exits.departing.push(ExitingContent {
            node,
            scope,
            container: self.node_ref(container),
            place: [frame.x - inside.x, frame.y - inside.y],
            over: false,
        });
        self.disable_input(scene, node);
        if passage.closes {
            self.separate_box(scene, node);
        }
        self.exits.leaving.push((passage, node));
    }

    pub(super) fn shift_exiting(&mut self, node: usize, by: f64) {
        let mut departing = self.exits.departing.iter_mut();
        if let Some(departing) = departing.find(|departing| departing.node == node) {
            departing.place[1] += by as f32;
        }
    }

    pub(super) fn shift_exiting_from(&mut self, container: usize, by: f64) {
        for at in 0..self.exits.departing.len() {
            let departing = &mut self.exits.departing[at];
            if departing.container.node == container {
                departing.place[1] += by as f32;
                let node = departing.node;
                self.reset_layout_animation(node);
                self.pending.lifted = true;
            }
        }
    }

    fn disable_input(&mut self, scene: &mut Scene, root: usize) {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            pending.extend(self.nodes.tree.children(node));
            self.end_flight(node);
            self.handlers.taps.remove(&node);
            self.handlers.long_presses.remove(&node);
            self.handlers.double_taps.remove(&node);
            self.handlers.pans.remove(&node);
            self.handlers.held_pans.remove(&node);
            self.handlers.inner_drags.remove(&node);
            self.handlers.pinches.remove(&node);
            self.handlers.touches.remove(&node);
            if self.fields.focused == Some(node) {
                self.leave_field();
            }
        }
        let mut within = vec![false; self.panes.all.len()];
        for &pane in &self.panes.order {
            let own = self.panes.moved[root] == Some(pane);
            within[pane] = own || (pane != 0 && within[self.panes[pane].parent]);
            if within[pane] {
                self.panes.all[pane].is_exiting = true;
                for (layer, _) in self.panes[pane].layer_placements([0.0, 0.0]) {
                    scene[layer].set_hit_testable(false);
                }
            }
        }
    }

    pub(super) fn finish_exit(&mut self, node: usize) {
        for departing in &mut self.exits.departing {
            departing.over |= departing.node == node;
        }
        self.pending.regions = true;
    }

    pub(super) fn remove_exited(&mut self, scene: &mut Scene, wanted: &mut Vec<DeferredWork>) {
        while let Some(at) = self
            .exits
            .departing
            .iter()
            .position(|departing| departing.over || !self.is_alive(departing.container))
        {
            let departing = self.exits.departing.swap_remove(at);
            self.remove(scene, departing.node);
            wanted.push(DeferredWork::Dispose(departing.scope));
        }
    }

    pub(super) fn exiting_origin(&self, node: usize) -> Option<(usize, [f32; 2])> {
        let mut departing = self.exits.departing.iter();
        let one = departing.find(|one| one.node == node)?;
        Some((one.container.node, one.place))
    }

    pub(super) fn exiting_nodes(&self) -> impl Iterator<Item = usize> + '_ {
        self.exits.departing.iter().map(|departing| departing.node)
    }
}

pub(super) fn animate_in(entering: Vec<TransitionState>) {
    for transition in entering {
        transition.away.set(1.0);
        spring(transition.away, 0.0, transition.spring);
    }
}

pub(super) fn animate_out(leaving: Vec<(TransitionState, usize)>) {
    for (transition, node) in leaving {
        let done = move || with(|host| host.finish_exit(node));
        spring_then(transition.away, 1.0, None, transition.spring, done);
    }
}

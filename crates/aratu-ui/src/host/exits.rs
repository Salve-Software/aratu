//! Content that was removed and is still animating out.

use aratu_layout::Axis;
use aratu_reactive::Scope;
use aratu_scene::Scene;
use rustc_hash::FxHashMap;

use super::dynamic::DeferredWork;
use super::end_lag::SpringingContent;
use super::layout_animation::{AnimatedLayout, SpringStart};
use super::mirror::mirrored_in;
use super::nodes::NodeRef;
use super::{Host, with};
use crate::transition::TransitionState;
use crate::{Animation, animate};

pub(super) struct ExitingContent {
    node: usize,
    scope: Scope,
    container: NodeRef,
    within: NodeRef,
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

pub(super) struct Animations {
    pub(super) shifted: Vec<SpringStart>,
    pub(super) coming: Vec<TransitionState>,
    pub(super) leaving: Vec<(TransitionState, usize)>,
    pub(super) sprung: Vec<SpringingContent>,
}

impl Animations {
    pub(super) fn forget_what_is_gone(&mut self) {
        self.shifted.retain(|(aside, ..)| aside.is_alive());
        self.coming.retain(|passage| passage.away.is_alive());
        (self.leaving).retain(|(passage, _)| passage.away.is_alive());
    }
}

impl Exits {
    pub(super) fn take_animations(&mut self) -> Animations {
        Animations {
            shifted: std::mem::take(&mut self.moved),
            coming: std::mem::take(&mut self.entering),
            leaving: std::mem::take(&mut self.leaving),
            sprung: std::mem::take(&mut self.sprung),
        }
    }

    pub(super) fn may_animate(&self) -> bool {
        !self.sprung.is_empty() || self.are_pending()
    }

    pub(super) fn are_pending(&self) -> bool {
        let passes = !self.entering.is_empty() || !self.leaving.is_empty();
        let lags = self.sprung.iter().any(SpringingContent::lags);
        passes || lags || !self.moved.is_empty()
    }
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
        let seen = seen && !self.is_of_another_item(container);
        let passage = self.exits.transitions.remove(&node);
        let Some(passage) = passage.filter(|passage| seen && !passage.leaves_at_once) else {
            self.remove_around_held(scene, node);
            wanted.push(DeferredWork::Dispose(scope));
            return;
        };
        let inside = self.nodes.frames[container];
        let place = if self.is_mirrored(container) {
            mirrored_in(inside, frame)
        } else {
            frame
        };
        let within = self.nodes.tree.parent(node).unwrap_or(container);
        self.nodes.tree.detach(node);
        self.nodes.lifts[node] = [0.0; 2];
        self.reset_layout_animation(node);
        self.exits.departing.push(ExitingContent {
            node,
            scope,
            container: self.node_ref(container),
            within: self.node_ref(within),
            place: [place.x - inside.x, place.y - inside.y],
            over: false,
        });
        self.disable_input(scene, node);
        if passage.closes {
            self.separate_box(scene, node);
        }
        self.exits.leaving.push((passage, node));
    }

    pub(super) fn shift_exiting(&mut self, node: usize, axis: Axis, by: f64) {
        let mut departing = self.exits.departing.iter_mut();
        if let Some(departing) = departing.find(|departing| departing.node == node) {
            departing.place[axis as usize] += by as f32;
        }
    }

    pub(super) fn shift_exiting_from(&mut self, container: usize, axis: Axis, by: f64) {
        for at in 0..self.exits.departing.len() {
            let departing = &mut self.exits.departing[at];
            if departing.container.node == container {
                departing.place[axis as usize] += by as f32;
                let node = departing.node;
                self.reset_layout_animation(node);
                self.pending.lifted = true;
            }
        }
    }

    // What is held by hand in it goes on hearing once it is elsewhere.
    fn disable_input(&mut self, scene: &mut Scene, root: usize) {
        let mut pending = vec![(root, false)];
        while let Some((node, is_held)) = pending.pop() {
            let is_held = is_held || self.drafts.is_by_hand(node);
            let children = self.nodes.tree.children(node);
            pending.extend(children.map(|child| (child, is_held)));
            self.end_flight(node);
            if !is_held {
                self.handlers.forget_gestures(node);
            }
            if self.fields.focused == Some(node) {
                self.leave_field();
            }
        }
        if let Some(own) = self.panes.moved.get(root) {
            self.set_exiting(scene, own, true);
        }
    }

    pub(super) fn set_exiting(&mut self, scene: &mut Scene, root: usize, is_exiting: bool) {
        let mut within = vec![false; self.panes.all.len()];
        for &pane in &self.panes.order {
            within[pane] = pane == root || (pane != 0 && within[self.panes[pane].parent]);
            if within[pane] {
                self.panes.all[pane].is_exiting = is_exiting;
                for (layer, _) in self.panes[pane].layer_placements([0.0, 0.0]) {
                    scene[layer].set_hit_testable(!is_exiting);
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
            .position(|departing| departing.over || self.has_lost_its_place(departing))
        {
            let departing = self.exits.departing.swap_remove(at);
            self.remove_around_held(scene, departing.node);
            wanted.push(DeferredWork::Dispose(departing.scope));
        }
    }

    // What moves it out ends with what it was shown by, and that may go before what it is drawn in.
    fn has_lost_its_place(&self, departing: &ExitingContent) -> bool {
        !(self.is_alive(departing.container) && self.is_alive(departing.within))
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

fn go(passage: TransitionState, to: f32) -> Animation {
    let animation = animate(passage.away, to, passage.spring);
    if passage.is_essential {
        animation.essential()
    } else {
        animation
    }
}

pub(super) fn animate_in(entering: Vec<TransitionState>) {
    for passage in entering {
        passage.away.set(1.0);
        go(passage, 0.0);
    }
}

pub(super) fn animate_out(leaving: Vec<(TransitionState, usize)>) {
    for (passage, node) in leaving {
        go(passage, 1.0).then(move || with(|host| host.finish_exit(node)));
    }
}

//! What a pointer that went past the slop takes along: what scrolls, or what is panned.

use aratu_layout::Axis;
use aratu_scene::Scene;

use super::Finger;
use super::pans::{Pan, PanPhase};
use crate::host::Host;
use crate::host::nodes::NodeRef;

/// How far a pointer travels before it drags instead of tapping, in points.
pub(crate) const SLOP: f32 = 10.0;

/// How far back the speed of a release is measured, in seconds.
pub(crate) const TRAIL: f64 = 0.1;

/// The slowest release that leaves the content coasting, in points per second.
const FLING: f32 = 50.0;

/// The slowest release that takes a paged element on to the next box, in points per second.
const PAGE_THROW: f32 = 300.0;

/// What follows a pointer that dragged past the slop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Follower {
    Pane(usize),
    Pan(NodeRef),
}

/// Where a pointer that something can follow went down and has been lately, and what follows it.
pub(crate) struct Drag {
    hit: Option<usize>,
    pane: Option<usize>,
    pub(crate) origin: [f32; 2],
    pub(crate) last: [f32; 2],
    pub(crate) follower: Option<Follower>,
    pub(crate) trail: Vec<(f64, [f32; 2])>,
}

/// What a move of the pointer did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Moved {
    Nothing,
    Dragged,
    Panned(NodeRef, Pan),
}

/// Whether a pointer that went down at one point is past the slop at another.
pub(crate) fn strays(from: [f32; 2], to: [f32; 2]) -> bool {
    (to[0] - from[0]).abs().max((to[1] - from[1]).abs()) >= SLOP
}

impl Host {
    /// Whether a pointer scrolls a pane.
    pub(crate) fn is_dragged(&self, pane: usize) -> bool {
        let mut fingers = self.pointers.fingers.iter();
        fingers.any(|finger| finger.scrolls() == Some(pane))
    }

    /// Whether a pointer takes something along.
    pub(crate) fn is_dragging(&self) -> bool {
        let mut fingers = self.pointers.fingers.iter();
        self.is_pinching() || fingers.any(|finger| finger.follower().is_some())
    }

    /// Has no pointer scroll a pane that goes, nor one that began over it.
    pub(crate) fn drop_drags_over(&mut self, pane: usize) {
        for finger in &mut self.pointers.fingers {
            let scrolls = finger.scrolls() == Some(pane);
            finger
                .drag
                .take_if(|drag| scrolls || drag.pane == Some(pane));
        }
    }

    /// Stops what is coasting in a pane and in the ones it is in; `true` when something was.
    fn catch(&mut self, mut pane: usize) -> bool {
        let mut caught = false;
        while pane != 0 {
            let current = &mut self.panes[pane];
            caught |= current.momentum.stop();
            caught |= current.elastic.as_ref().is_some_and(|e| e.offset() != 0.0);
            pane = current.parent;
        }
        caught
    }

    /// Gets ready to follow a pointer from where it is; `true` when it stopped coasting content.
    pub(crate) fn drag_from(
        &mut self,
        scene: &Scene,
        hit: Option<usize>,
        at: [f32; 2],
        touch: bool,
        now: f64,
    ) -> (Option<Drag>, bool) {
        let pane = match touch {
            true => self.pane_at(scene, at[0], at[1]),
            false => None,
        };
        let pans = &self.listeners.pans;
        let pans = self.ancestors(hit).any(|node| pans.contains_key(&node));
        let drag = (pane.is_some() || pans).then(|| Drag {
            hit,
            pane,
            origin: at,
            last: at,
            follower: None,
            trail: vec![(now, at)],
        });
        (drag, pane.is_some_and(|pane| self.catch(pane)))
    }

    /// Whether a pane has somewhere to go when the pointer moves it by `travel`.
    fn gives(&self, pane: usize, travel: f32) -> bool {
        let pane = &self.panes[pane];
        match travel > 0.0 {
            true => pane.scrolled > 0.0,
            false => pane.scrolled < pane.extent,
        }
    }

    /// The innermost that goes the pointer's way; a pane at its end gives way to a pan outside.
    fn follower(&self, drag: &Drag, to: [f32; 2]) -> Option<Follower> {
        let space = drag.pane.unwrap_or(0);
        let (from, to) = (self.unturned(space, drag.origin), self.unturned(space, to));
        let travel = [to[0] - from[0], to[1] - from[1]];
        let axis = Axis::dominant(travel[0], travel[1]);
        let mut at_its_end = None;
        for node in self.ancestors(drag.hit) {
            let pan = self.listeners.pans.get(&node);
            if pan.is_some_and(|pan| pan.takes(axis, travel)) {
                return Some(Follower::Pan(self.node_ref(node)));
            }
            let Some(pane) = self.panes.of_node[node].filter(|_| drag.pane.is_some()) else {
                continue;
            };
            let scrolls = &self.panes[pane];
            if scrolls.axis == axis && scrolls.extent > 0.0 {
                if self.gives(pane, axis.component(travel[0], travel[1])) {
                    return Some(Follower::Pane(at_its_end.unwrap_or(pane)));
                }
                at_its_end = at_its_end.or(Some(pane));
            }
        }
        at_its_end
            .or_else(|| self.along(drag.pane?, axis))
            .map(Follower::Pane)
    }

    /// The same, unless it follows another pointer already.
    fn free_follower(&self, drag: &Drag, to: [f32; 2]) -> Option<Follower> {
        let follower = self.follower(drag, to)?;
        let mut others = self.pointers.fingers.iter();
        let follows = others.any(|other| other.follower() == Some(follower));
        (!follows).then_some(follower)
    }

    /// Has what follows a pointer go with it, or finds it once that is past the slop.
    pub(crate) fn drag_move(&mut self, finger: &mut Finger, now: f64) -> Moved {
        let to = finger.at;
        let Some(mut drag) = finger.drag.take() else {
            return Moved::Nothing;
        };
        if drag.follower.is_none() {
            if !strays(drag.origin, to) {
                finger.drag = Some(drag);
                return Moved::Nothing;
            }
            let Some(follower) = self.free_follower(&drag, to) else {
                return match drag.pane {
                    Some(_) => Moved::Dragged,
                    None => Moved::Nothing,
                };
            };
            (drag.follower, drag.origin, drag.last) = (Some(follower), to, to);
        }
        let before = std::mem::replace(&mut drag.last, to);
        drag.trail.retain(|(then, _)| now - then <= TRAIL);
        drag.trail.push((now, to));
        let moved = match drag.follower {
            Some(Follower::Pane(pane)) => {
                let (from, to) = (self.unturned(pane, before), self.unturned(pane, to));
                let axis = self.panes[pane].axis;
                self.drag_by(pane, axis.component(from[0] - to[0], from[1] - to[1]));
                Moved::Dragged
            }
            Some(Follower::Pan(target)) if self.holds(target) => {
                Moved::Panned(target, self.pan(PanPhase::Moved, target, &drag, now))
            }
            _ => return Moved::Dragged,
        };
        finger.drag = Some(drag);
        moved
    }

    /// Lets go of a pane as fast as a pointer took it along; `true` when it goes on by itself.
    fn throw(&mut self, pane: usize, drag: &Drag, now: f64) -> bool {
        let [across, down] = self.speed_along(pane, &drag.trail, now);
        let speed = -self.panes[pane].axis.component(across, down);
        let speed = if speed.is_finite() { speed } else { 0.0 };
        let returns = self.release_edge(pane, speed);
        let page = f64::from(self.viewport_axis(pane));
        let current = &mut self.panes[pane];
        let goes_on = match current.paged && page > 0.0 {
            _ if returns => true,
            true => {
                let to = page_after(current.scrolled / page, speed) * page;
                let way = to.clamp(0.0, current.extent) - current.scrolled;
                current.momentum.toward(way as f32, speed)
            }
            false => speed.abs() >= FLING && current.momentum.start(speed),
        };
        if goes_on {
            current.released_at = Some(now);
        }
        goes_on
    }

    /// The pointer lifted; `true` when it left content coasting, and what it was panning.
    pub(crate) fn drag_end(
        &mut self,
        drag: Option<Drag>,
        now: f64,
    ) -> (bool, Option<(NodeRef, Pan)>) {
        let Some(drag) = drag else {
            return (false, None);
        };
        match drag.follower {
            Some(Follower::Pan(target)) if self.holds(target) => {
                let released = self.pan(PanPhase::Released, target, &drag, now);
                (false, Some((target, released)))
            }
            Some(Follower::Pane(pane)) => (self.throw(pane, &drag, now), None),
            _ => (false, None),
        }
    }

    /// The pointer was taken away: as `drag_end`, with no speed.
    pub(crate) fn drag_cancel(&mut self, drag: Option<Drag>) -> (bool, Option<(NodeRef, Pan)>) {
        let Some(drag) = drag else {
            return (false, None);
        };
        match drag.follower {
            Some(Follower::Pan(target)) if self.holds(target) => {
                let cancelled = self.pan(PanPhase::Cancelled, target, &drag, 0.0);
                (false, Some((target, cancelled)))
            }
            Some(Follower::Pane(pane)) => (self.release_edge(pane, 0.0), None),
            _ => (false, None),
        }
    }
}

/// The page to come to rest at from where one is, in pages, once let go at a speed.
fn page_after(at: f64, speed: f32) -> f64 {
    match speed.abs() >= PAGE_THROW {
        true if speed > 0.0 => at.floor() + 1.0,
        true => at.ceil() - 1.0,
        false => at.round(),
    }
}

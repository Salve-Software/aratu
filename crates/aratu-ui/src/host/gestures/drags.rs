//! Drags: a pointer that moved past the slop scrolls a pane or pans an element.

use std::rc::Rc;

use aratu_layout::Axis;
use aratu_shell::Pointer;

use super::Finger;
use super::inner_drags::{SharedDrag, SharedStep};
use super::pans::{Pan, PanPhase, PanTarget};
use crate::element::lists::KeyboardDismiss;
use crate::host::Host;
use crate::host::gestures::handlers::GestureHandlers;
use crate::host::nodes::NodeRef;

pub(crate) const SLOP: f32 = 10.0;
pub(crate) const VELOCITY_WINDOW: f64 = 0.1;
const MIN_FLING_SPEED: f32 = 50.0;
const MIN_PAGE_FLING_SPEED: f32 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragTarget {
    Pane(usize),
    Pan(PanTarget),
}

pub(crate) struct Drag {
    hit: Option<usize>,
    pane: Option<usize>,
    pub(crate) down: [f32; 2],
    pub(crate) origin: [f32; 2],
    pub(crate) last: [f32; 2],
    pub(crate) target: Option<DragTarget>,
    takers: Option<Rc<[NodeRef]>>,
    pub(crate) trail: Vec<(f64, [f32; 2])>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DragOutcome {
    Nothing,
    Dragged,
    Panned(PanTarget, Pan),
    Shared(SharedDrag),
}

#[derive(Default)]
pub(crate) struct DragEnd {
    pub(crate) is_scrolling: bool,
    pub(crate) panned: Option<(PanTarget, Pan)>,
    pub(crate) shared: Option<SharedDrag>,
}

pub(crate) fn is_past_slop(from: [f32; 2], to: [f32; 2]) -> bool {
    is_apart(from, to, SLOP)
}

pub(crate) fn is_apart(from: [f32; 2], to: [f32; 2], least: f32) -> bool {
    (to[0] - from[0]).abs().max((to[1] - from[1]).abs()) >= least
}

impl Host {
    pub(crate) fn is_dragged(&self, pane: usize) -> bool {
        let mut fingers = self.pointers.fingers.iter();
        fingers.any(|finger| finger.scrolled_pane() == Some(pane))
    }

    pub(crate) fn is_dragging(&self) -> bool {
        let mut fingers = self.pointers.fingers.iter();
        self.is_pinching() || fingers.any(|finger| finger.drag_target().is_some())
    }

    pub(crate) fn cancel_drags_in(&mut self, pane: usize) {
        for finger in &mut self.pointers.fingers {
            let scrolls = finger.scrolled_pane() == Some(pane);
            finger
                .drag
                .take_if(|drag| scrolls || drag.pane == Some(pane));
        }
    }

    fn stop_scrolling(&mut self, mut pane: usize) -> bool {
        let mut caught = false;
        while pane != 0 {
            let current = &mut self.panes[pane];
            caught |= current.momentum.stop();
            caught |= current.elastic.as_ref().is_some_and(|e| e.offset() != 0.0);
            pane = current.parent;
        }
        caught
    }

    pub(crate) fn start_drag(
        &mut self,
        hit: Option<usize>,
        at: [f32; 2],
        touch: bool,
        now: f64,
    ) -> (Option<Drag>, bool) {
        let pane = touch.then(|| self.pane_around(hit)).flatten();
        let GestureHandlers {
            pans, held_pans, ..
        } = &self.handlers;
        let is_dragged =
            |node: usize| pans.contains_key(&node) || (!touch && held_pans.contains_key(&node));
        let pans = self.ancestors(hit).any(is_dragged);
        let drag = (pane.is_some() || pans).then(|| Drag {
            hit,
            pane,
            down: at,
            origin: at,
            last: at,
            target: None,
            takers: None,
            trail: vec![(now, at)],
        });
        (drag, pane.is_some_and(|pane| self.stop_scrolling(pane)))
    }

    fn can_scroll(&self, pane: usize, travel: f32) -> bool {
        let pane = &self.panes[pane];
        if travel > 0.0 {
            pane.scrolled > 0.0
        } else {
            pane.scrolled < pane.extent
        }
    }

    pub(crate) fn target_of_travel(
        &self,
        hit: Option<usize>,
        pane: Option<usize>,
        travel: [f32; 2],
    ) -> Option<DragTarget> {
        let space = pane.unwrap_or(0);
        let (from, to) = (self.to_pane(space, [0.0; 2]), self.to_pane(space, travel));
        let travel = [to[0] - from[0], to[1] - from[1]];
        let axis = Axis::dominant(travel[0], travel[1]);
        let way = axis.component(travel[0], travel[1]);
        let mut at_its_end = None;
        for node in self.ancestors(hit) {
            let pan = self.handlers.pans.get(&node);
            if pan.is_some_and(|pan| pan.accepts(travel)) {
                return Some(DragTarget::Pan(PanTarget {
                    element: self.node_ref(node),
                    was_held: false,
                }));
            }
            let scrolled = self.scroll_along(node, axis).filter(|_| pane.is_some());
            let can_move = |pane: &usize| {
                let is_pulled = way > 0.0 && self.panes[*pane].pull.is_some();
                is_pulled || self.can_scroll(*pane, way) || self.takers_around(*pane).is_some()
            };
            if let Some(scrolled) = scrolled.filter(can_move) {
                return Some(DragTarget::Pane(scrolled));
            }
            at_its_end = at_its_end.or(scrolled);
            if self.handlers.drag_containers.contains(&node) {
                return at_its_end.map(DragTarget::Pane);
            }
        }
        at_its_end
            .or_else(|| self.scrollable_along(pane?, axis))
            .map(DragTarget::Pane)
    }

    pub(crate) fn wheel_target(&self, pane: usize, axis: Axis, by: f32) -> Option<usize> {
        let innermost = self.scrollable_along(pane, axis)?;
        for node in self.ancestors(self.panes[innermost].node) {
            let scrolled = self.scroll_along(node, axis);
            if scrolled.is_some_and(|scrolled| self.can_scroll(scrolled, -by)) {
                return scrolled;
            }
            if self.handlers.drag_containers.contains(&node) {
                break;
            }
        }
        Some(innermost)
    }

    fn scroll_along(&self, node: usize, axis: Axis) -> Option<usize> {
        self.panes.of_node[node]
            .filter(|pane| self.panes[*pane].axis == axis && self.takes_drags(*pane))
    }

    pub(crate) fn free_drag_target(&self, drag: &Drag, to: [f32; 2]) -> Option<DragTarget> {
        let travel = [to[0] - drag.origin[0], to[1] - drag.origin[1]];
        let follower = self.target_of_travel(drag.hit, drag.pane, travel)?;
        let mut others = self.pointers.fingers.iter();
        let follows = others.any(|other| other.drag_target() == Some(follower));
        (!follows).then_some(follower)
    }

    pub(crate) fn drag_move(&mut self, finger: &mut Finger, now: f64) -> DragOutcome {
        let to = finger.at;
        let Some(mut drag) = finger.drag.take() else {
            return DragOutcome::Nothing;
        };
        if drag.target.is_none() {
            if !is_past_slop(drag.origin, to) {
                finger.drag = Some(drag);
                return DragOutcome::Nothing;
            }
            let follower = self.free_drag_target(&drag, to);
            let follower = follower.or_else(|| self.held_target(finger));
            let Some(follower) = follower else {
                return match drag.pane {
                    Some(_) => DragOutcome::Dragged,
                    None => DragOutcome::Nothing,
                };
            };
            (drag.target, drag.origin, drag.last) = (Some(follower), to, to);
            if let DragTarget::Pane(pane) = follower {
                drag.takers = self.takers_around(pane);
                if self.keyboard_dismiss(pane) == KeyboardDismiss::OnDrag {
                    self.leave_field();
                }
            }
        }
        let before = std::mem::replace(&mut drag.last, to);
        drag.trail.retain(|(then, _)| now - then <= VELOCITY_WINDOW);
        drag.trail.push((now, to));
        let moved = match drag.target {
            Some(DragTarget::Pane(pane)) => {
                let (from, to) = (self.to_pane(pane, before), self.to_pane(pane, to));
                let axis = self.panes[pane].axis;
                let by = axis.component(from[0] - to[0], from[1] - to[1]);
                let shared = self.shared(pane, &drag, SharedStep::Moved(by));
                shared.map_or_else(
                    || {
                        let by = self.pull_by(pane, by);
                        self.drag_by(pane, by);
                        DragOutcome::Dragged
                    },
                    DragOutcome::Shared,
                )
            }
            Some(DragTarget::Pan(target)) if self.is_alive(target.element) => {
                let moved = self.pan(PanPhase::Moved, target.element, &drag, now);
                DragOutcome::Panned(target, moved)
            }
            _ => return DragOutcome::Dragged,
        };
        finger.drag = Some(drag);
        moved
    }

    fn shared(&self, pane: usize, drag: &Drag, step: SharedStep) -> Option<SharedDrag> {
        Some(SharedDrag {
            takers: Rc::clone(drag.takers.as_ref()?),
            scroller: self.node_ref(self.panes[pane].node?),
            step,
        })
    }

    // What a finger drags once it was held, a mouse drags at once.
    fn held_target(&self, finger: &Finger) -> Option<DragTarget> {
        let hit = finger.hit.filter(|_| finger.pointer == Pointer::Mouse);
        let element = self.handler_node(hit?, &self.handlers.held_pans)?;
        let target = PanTarget {
            element,
            was_held: true,
        };
        Some(DragTarget::Pan(target))
    }

    pub(crate) fn drag_after_hold(
        &mut self,
        finger: &mut Finger,
        element: NodeRef,
        now: f64,
    ) -> Option<(PanTarget, Pan)> {
        if !self.handlers.held_pans.contains_key(&element.node) {
            return None;
        }
        let target = PanTarget {
            element,
            was_held: true,
        };
        let drag = Drag {
            hit: finger.hit,
            pane: None,
            down: finger.at,
            origin: finger.at,
            last: finger.at,
            target: Some(DragTarget::Pan(target)),
            takers: None,
            trail: vec![(now, finger.at)],
        };
        let began = self.pan(PanPhase::Moved, element, &drag, now);
        finger.drag = Some(drag);
        Some((target, began))
    }

    fn speed_of(&self, pane: usize, drag: &Drag, now: f64) -> f32 {
        let [across, down] = self.velocity_in(pane, &drag.trail, now);
        let speed = -self.panes[pane].axis.component(across, down);
        if speed.is_finite() { speed } else { 0.0 }
    }

    pub(super) fn release_at(&mut self, pane: usize, speed: f32, now: f64) -> bool {
        let returns = self.release_edge(pane, speed);
        self.end_pull(pane);
        let page = f64::from(self.viewport_axis(pane));
        let current = &mut self.panes[pane];
        let goes_on = match current.paged && page > 0.0 {
            _ if returns => true,
            true => {
                let to = page_after(current.scrolled / page, speed) * page;
                let way = to.clamp(0.0, current.extent) - current.scrolled;
                current.momentum.toward(way as f32, speed)
            }
            false => speed.abs() >= MIN_FLING_SPEED && current.momentum.start(speed),
        };
        if goes_on {
            current.released_at = Some(now);
        }
        goes_on
    }

    pub(crate) fn drag_end(&mut self, drag: Option<Drag>, now: f64) -> DragEnd {
        let Some(drag) = drag else {
            return DragEnd::default();
        };
        match drag.target {
            Some(DragTarget::Pan(target)) if self.is_alive(target.element) => DragEnd {
                panned: Some((
                    target,
                    self.pan(PanPhase::Released, target.element, &drag, now),
                )),
                ..DragEnd::default()
            },
            Some(DragTarget::Pane(pane)) => {
                let speed = self.speed_of(pane, &drag, now);
                self.end_scroll(pane, &drag, speed, now)
            }
            _ => DragEnd::default(),
        }
    }

    pub(crate) fn drag_cancel(&mut self, drag: Option<Drag>, now: f64) -> DragEnd {
        let Some(drag) = drag else {
            return DragEnd::default();
        };
        match drag.target {
            Some(DragTarget::Pan(target)) if self.is_alive(target.element) => DragEnd {
                panned: Some((
                    target,
                    self.pan(PanPhase::Cancelled, target.element, &drag, 0.0),
                )),
                ..DragEnd::default()
            },
            Some(DragTarget::Pane(pane)) => self.end_scroll(pane, &drag, 0.0, now),
            _ => DragEnd::default(),
        }
    }

    fn end_scroll(&mut self, pane: usize, drag: &Drag, speed: f32, now: f64) -> DragEnd {
        let shared = self.shared(pane, drag, SharedStep::Released { speed, now });
        DragEnd {
            is_scrolling: shared.is_some() || self.release_at(pane, speed, now),
            panned: None,
            shared,
        }
    }
}

fn page_after(at: f64, speed: f32) -> f64 {
    match speed.abs() >= MIN_PAGE_FLING_SPEED {
        true if speed > 0.0 => at.floor() + 1.0,
        true => at.ceil() - 1.0,
        false => at.round(),
    }
}

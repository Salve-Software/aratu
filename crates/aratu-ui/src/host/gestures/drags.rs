//! Drags: a pointer that moved past the slop scrolls a pane or pans an element.

use std::rc::Rc;

use aratu_layout::Axis;
use aratu_shell::Pointer;

use super::Finger;
use super::inner_drags::{SharedDrag, SharedStep};
use super::pans::{Pan, PanPhase, PanTarget};
use crate::element::lists::KeyboardDismiss;
use crate::host::gestures::handlers::GestureHandlers;
use crate::host::less_motion::is_asked;
use crate::host::nodes::NodeRef;
use crate::host::way::BOTH_AXES;
use crate::host::{Host, with};
use crate::system::{System, system};

pub(crate) const SLOP: f32 = 10.0;
pub(crate) const VELOCITY_WINDOW: f64 = 0.1;
const MIN_PAGE_FLING_SPEED: f32 = 300.0;

// That of `ViewConfiguration` on Android, and the one measured in a `UIScrollView` of iOS 27.
fn least_speed_of_a_fling() -> f32 {
    match system() {
        System::Iphone => 250.0,
        System::Android | System::Desktop => 50.0,
    }
}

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
    pub(super) told: [f32; 2],
    pub(crate) target: Option<DragTarget>,
    is_past_slop: bool,
    stopped: Option<usize>,
    takers: Option<Rc<[NodeRef]>>,
    pub(crate) trail: Vec<(f64, [f32; 2])>,
}

impl Drag {
    fn new(hit: Option<usize>, pane: Option<usize>, at: [f32; 2], now: f64) -> Self {
        Self {
            hit,
            pane,
            down: at,
            origin: at,
            last: at,
            told: at,
            target: None,
            is_past_slop: false,
            stopped: None,
            takers: None,
            trail: vec![(now, at)],
        }
    }

    pub(super) fn has_stopped_a_scroll(&self) -> bool {
        self.stopped.is_some()
    }

    pub(super) fn decided_target(&self) -> Option<DragTarget> {
        self.target.filter(|_| self.is_past_slop)
    }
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

pub(crate) fn flick_to_next_page(scroller: NodeRef, axis: Axis, is_forward: bool) {
    with(|host| {
        let Some(pane) = host.scroller_of(scroller) else {
            return;
        };
        let goes_on = is_forward != host.runs_against_the_app(pane, axis);
        let speed = if goes_on {
            MIN_PAGE_FLING_SPEED
        } else {
            -MIN_PAGE_FLING_SPEED
        };
        host.release_at(pane, axis, [speed, speed.abs()], f64::INFINITY);
    });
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

    pub(crate) fn let_go_of(&mut self, pane: usize) {
        let mut fingers = self.pointers.fingers.iter_mut();
        if let Some(finger) = fingers.find(|finger| finger.scrolled_pane() == Some(pane)) {
            finger.drag = None;
        }
    }

    // Returns the innermost pane that still moved by itself, of this one and those around it.
    fn stop_scrolling(&mut self, mut pane: usize) -> Option<usize> {
        let mut stopped = None;
        while pane != 0 {
            let is_dragged = self.is_dragged(pane);
            let current = &mut self.panes[pane];
            let returns = !is_dragged && current.is_past_an_end();
            let mut moved = false;
            for way in current.ways_mut() {
                moved |= way.momentum.stop();
            }
            if moved || returns {
                stopped = stopped.or(Some(pane));
            }
            pane = current.parent;
        }
        stopped
    }

    pub(crate) fn stop_scroll_under(&mut self, finger: &Finger) -> Option<Drag> {
        let is_touch = finger.pointer != Pointer::Mouse;
        let pane = self.pane_around(finger.hit).filter(|_| is_touch);
        let stopped = self.stop_scrolling(pane?)?;
        Some(Drag {
            target: Some(DragTarget::Pane(stopped)),
            stopped: Some(stopped),
            takers: self.takers_around(stopped),
            ..Drag::new(finger.hit, pane, finger.at, finger.down_at)
        })
    }

    pub(crate) fn start_drag(
        &self,
        hit: Option<usize>,
        at: [f32; 2],
        touch: bool,
        now: f64,
    ) -> Option<Drag> {
        let pane = touch.then(|| self.pane_around(hit)).flatten();
        let GestureHandlers {
            pans, held_pans, ..
        } = &self.handlers;
        let is_dragged =
            |node: usize| pans.contains_key(&node) || (!touch && held_pans.contains_key(&node));
        let pans = self.ancestors(hit).any(is_dragged);
        (pane.is_some() || pans).then(|| Drag::new(hit, pane, at, now))
    }

    pub(super) fn can_follow(&self, pane: usize, axis: Axis, finger: f32) -> bool {
        let way = self.panes[pane].way_along(axis);
        way.is_some_and(|way| way.can_follow(finger))
    }

    pub(super) fn travel_in(&self, pane: usize, travel: [f32; 2]) -> [f32; 2] {
        let (from, to) = (self.to_pane(pane, [0.0; 2]), self.to_pane(pane, travel));
        [to[0] - from[0], to[1] - from[1]]
    }

    pub(crate) fn target_of_travel(
        &self,
        hit: Option<usize>,
        pane: Option<usize>,
        travel: [f32; 2],
    ) -> Option<DragTarget> {
        let of_finger = self.travel_in(pane.unwrap_or(0), travel);
        let axis = Axis::dominant(of_finger[0], of_finger[1]);
        let mut at_its_end = None;
        for node in self.ancestors(hit) {
            let travel = self.turned_in(node, of_finger);
            let way = axis.component(travel[0], travel[1]);
            let pan = self.handlers.pans.get(&node);
            let is_wanted = pan.is_some_and(|pan| pan.accepts(travel));
            if is_wanted && !self.takes_no_fingers(node) {
                return Some(DragTarget::Pan(PanTarget {
                    element: self.node_ref(node),
                    was_held: false,
                }));
            }
            let scrolled = self.scroll_along(node, axis).filter(|_| pane.is_some());
            let can_move = |pane: &usize| {
                let is_pulled = way > 0.0 && self.panes[*pane].pull.is_some();
                is_pulled
                    || self.can_follow(*pane, axis, way)
                    || self.takers_around(*pane).is_some()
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
            let goes_on = |pane| self.can_follow(pane, axis, -self.turned_along(pane, axis, by));
            if scrolled.is_some_and(goes_on) {
                return scrolled;
            }
            if self.handlers.drag_containers.contains(&node) {
                break;
            }
        }
        Some(innermost)
    }

    fn scroll_along(&self, node: usize, axis: Axis) -> Option<usize> {
        self.panes
            .of_node
            .get(node)
            .filter(|pane| self.takes_drags_along(*pane, axis))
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
        if !drag.is_past_slop && is_past_slop(drag.origin, to) {
            drag.is_past_slop = true;
            self.choose_target(&mut drag, finger, now);
            if drag.target.is_none() {
                return match drag.pane {
                    Some(_) => DragOutcome::Dragged,
                    None => DragOutcome::Nothing,
                };
            }
        }
        if drag.target.is_none() {
            finger.drag = Some(drag);
            return DragOutcome::Nothing;
        }
        let before = std::mem::replace(&mut drag.last, to);
        drag.trail.retain(|(then, _)| now - then <= VELOCITY_WINDOW);
        drag.trail.push((now, to));
        let moved = match drag.target {
            Some(DragTarget::Pane(pane)) => {
                let (from, to) = (self.to_pane(pane, before), self.to_pane(pane, to));
                let by = |host: &Self, axis: Axis| {
                    let by = axis.component(from[0] - to[0], from[1] - to[1]);
                    host.turned_along(pane, axis, by)
                };
                if let Some(axis) = self.panes[pane].across.as_ref().map(|way| way.axis) {
                    self.drag_by(pane, axis, by(self, axis));
                }
                let axis = self.panes[pane].way.axis;
                let by = by(self, axis);
                let shared = self.shared(pane, &drag, SharedStep::Moved(by));
                shared.map_or_else(
                    || {
                        let by = self.pull_by(pane, by);
                        self.drag_by(pane, axis, by);
                        DragOutcome::Dragged
                    },
                    DragOutcome::Shared,
                )
            }
            Some(DragTarget::Pan(target)) if self.is_alive(target.element) => {
                let moved = self.pan(PanPhase::Moved, target.element, &mut drag, now);
                DragOutcome::Panned(target, moved)
            }
            _ => return DragOutcome::Dragged,
        };
        finger.drag = Some(drag);
        moved
    }

    fn choose_target(&mut self, drag: &mut Drag, finger: &Finger, now: f64) {
        let to = finger.at;
        if !self.keeps_what_it_stopped(drag, to) {
            let target = self.free_drag_target(drag, to);
            let target = target.or_else(|| self.held_target(finger));
            if let Some(stopped) = drag.stopped.filter(|_| target.is_some()) {
                for axis in BOTH_AXES {
                    self.release_at(stopped, axis, [0.0; 2], now);
                }
            }
            if target.is_some() || drag.stopped.is_none() {
                drag.target = target;
                [drag.origin, drag.last, drag.told] = [to; 3];
            }
        }
        if let Some(DragTarget::Pane(pane)) = drag.target {
            drag.takers = self.takers_around(pane);
            if self.keyboard_dismiss(pane) == KeyboardDismiss::OnDrag {
                self.leave_field();
            }
        }
    }

    fn keeps_what_it_stopped(&self, drag: &Drag, to: [f32; 2]) -> bool {
        let Some(stopped) = drag.stopped else {
            return false;
        };
        let travel = [to[0] - drag.origin[0], to[1] - drag.origin[1]];
        let [across, down] = self.travel_in(stopped, travel);
        let way = self.panes[stopped].way_along(Axis::dominant(across, down));
        drag.takers.is_some() || way.is_some()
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
        let mut drag = Drag {
            target: Some(DragTarget::Pan(target)),
            is_past_slop: true,
            ..Drag::new(finger.hit, None, finger.at, now)
        };
        let began = self.pan(PanPhase::Moved, element, &mut drag, now);
        finger.drag = Some(drag);
        Some((target, began))
    }

    fn velocity_of(&self, pane: usize, drag: &Drag, now: f64) -> [f32; 2] {
        let [x, y] = self.velocity_in(pane, &drag.trail, now);
        let across = self.turned_along(pane, Axis::Horizontal, x);
        [across, y].map(|speed| if speed.is_finite() { -speed } else { 0.0 })
    }

    // The speed along the axis, and that of the whole movement that it is a part of.
    pub(super) fn release_at(
        &mut self,
        pane: usize,
        axis: Axis,
        [speed, whole]: [f32; 2],
        now: f64,
    ) -> bool {
        let returns = self.release_edge(pane, axis, if is_asked() { 0.0 } else { speed });
        self.end_pull(pane);
        let page = f64::from(self.viewport_along(pane, axis));
        let Some(way) = self.panes[pane].way_along_mut(axis) else {
            return false;
        };
        let goes_on = match way.paged && page > 0.0 {
            _ if returns => true,
            true => {
                let start = way.travel.least;
                let to = page_after((way.scrolled - start) / page, speed) * page + start;
                let left = way.travel.clamp(to) - way.scrolled;
                way.momentum.toward(left as f32, speed)
            }
            false => whole >= least_speed_of_a_fling() && way.momentum.start(speed, whole),
        };
        if goes_on {
            way.released_at = Some(now);
        }
        goes_on
    }

    pub(crate) fn drag_end(&mut self, drag: Option<Drag>, now: f64) -> DragEnd {
        let Some(mut drag) = drag else {
            return DragEnd::default();
        };
        match drag.target {
            Some(DragTarget::Pan(target)) if self.is_alive(target.element) => DragEnd {
                panned: Some((
                    target,
                    self.pan(PanPhase::Released, target.element, &mut drag, now),
                )),
                ..DragEnd::default()
            },
            Some(DragTarget::Pane(pane)) => {
                let velocity = self.velocity_of(pane, &drag, now);
                self.end_scroll(pane, &drag, velocity, now)
            }
            _ => DragEnd::default(),
        }
    }

    pub(crate) fn drag_cancel(&mut self, drag: Option<Drag>, now: f64) -> DragEnd {
        let Some(mut drag) = drag else {
            return DragEnd::default();
        };
        match drag.target {
            Some(DragTarget::Pan(target)) if self.is_alive(target.element) => DragEnd {
                panned: Some((
                    target,
                    self.pan(PanPhase::Cancelled, target.element, &mut drag, 0.0),
                )),
                ..DragEnd::default()
            },
            Some(DragTarget::Pane(pane)) => self.end_scroll(pane, &drag, [0.0; 2], now),
            _ => DragEnd::default(),
        }
    }

    fn end_scroll(&mut self, pane: usize, drag: &Drag, [x, y]: [f32; 2], now: f64) -> DragEnd {
        let axis = self.panes[pane].way.axis;
        let across = self.panes[pane].across.as_ref().map(|way| way.axis);
        let is_free = self.panes[pane].scrolls() == [true; 2];
        let along = |axis: Axis| {
            let speed = axis.component(x, y);
            [speed, if is_free { x.hypot(y) } else { speed.abs() }]
        };
        let goes_aside = across.is_some_and(|axis| self.release_at(pane, axis, along(axis), now));
        let speed = axis.component(x, y);
        let shared = self.shared(pane, drag, SharedStep::Released { speed, now });
        let goes_on = shared.is_some() || self.release_at(pane, axis, along(axis), now);
        DragEnd {
            is_scrolling: goes_on || goes_aside,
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

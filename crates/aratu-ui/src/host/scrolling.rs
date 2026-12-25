//! Scroll offsets, moved by a wheel, a finger, inertia or the app.

use std::time::{Duration, Instant};

use aratu_layout::Axis;
use aratu_reactive::Signal;
use aratu_scene::Scene;

use super::baking::unbake;
use super::fields::selection::tell_selections;
use super::gestures::handlers::press_outside;
use super::nodes::NodeRef;
use super::panes::Pane;
use super::{Host, with};
use crate::clock;

const WHEEL_PAUSE: Duration = Duration::from_millis(150);

// A wheel moves the same element until it pauses, even past its end.
#[derive(Clone, Copy)]
pub(crate) struct WheelRun {
    element: NodeRef,
    axis: Axis,
    pointer: [f32; 2],
    last: Instant,
}

impl Host {
    fn pane_of_run(&self, axis: Axis, pointer: [f32; 2], now: Instant) -> Option<usize> {
        let run = self.pointers.wheel?;
        let goes_on = (run.axis, run.pointer) == (axis, pointer)
            && now.saturating_duration_since(run.last) < WHEEL_PAUSE
            && self.is_alive(run.element);
        let pane = self
            .panes
            .of_node
            .get(run.element.node)
            .filter(|_| goes_on)?;
        (!self.panes[pane].is_exiting).then_some(pane)
    }

    pub(super) fn scroll(&mut self, pane: usize, by: f32) -> bool {
        let has_moved = self.panes[pane].way.go(by);
        self.pending.scroll |= has_moved;
        has_moved
    }

    pub(super) fn viewport_axis(&self, index: usize) -> f32 {
        let pane = &self.panes[index];
        pane.node.map_or(0.0, |node| {
            let frame = self.nodes.frames[node];
            pane.way.axis.component(frame.w, frame.h)
        })
    }

    pub(super) fn drag_by(&mut self, index: usize, by: f32) -> bool {
        let viewport = self.viewport_axis(index);
        let has_moved = self.panes[index].way.drag(by, viewport);
        self.pending.scroll |= has_moved;
        has_moved
    }

    pub(super) fn scroll_to(&mut self, pane: usize, to: f64) {
        self.pending.scroll |= self.panes[pane].way.go_to(to);
    }

    // A position of zero at first is the start of the content, wherever that is.
    pub(super) fn open_at(&mut self, pane: usize, to: f64) {
        let start = self.panes[pane].way.travel.least;
        self.scroll_to(pane, if to == 0.0 { start } else { to });
        self.panes[pane].way.published_offset = to;
    }

    pub(super) fn lock_scroll(&mut self, index: usize, is_locked: bool) {
        self.panes[index].is_locked = is_locked;
        if is_locked {
            self.let_go_of(index);
            self.end_glide(index);
            self.panes[index].way.momentum.stop();
            self.release_edge(index, 0.0);
        }
    }

    fn changed_positions(&mut self) -> Vec<(Signal<f64>, f64)> {
        let glides = &self.motions.glides;
        let moved = |index: usize| {
            let pane = &mut self.panes.all[index];
            let position = pane
                .way
                .position
                .filter(|_| pane.way.published_offset != pane.way.scrolled)?;
            if glides.iter().any(|glide| glide.pane == index) {
                return None;
            }
            pane.way.published_offset = pane.way.scrolled;
            Some((position, pane.way.scrolled))
        };
        let scrollers = self.panes.scrollers.iter().copied();
        scrollers.filter_map(moved).collect()
    }

    pub(super) fn release_edge(&mut self, index: usize, speed: f32) -> bool {
        let viewport = self.viewport_axis(index);
        self.panes[index].way.release_edge(speed, viewport)
    }
}

pub(super) fn publish_signals() -> bool {
    let (moved, pulled, sizes, mut told) = with(|host| {
        let mut told = host.changed_focus_signals();
        told.extend(host.edges_near());
        let sizes = host.changed_sizes();
        (host.changed_positions(), host.changed_pulls(), sizes, told)
    });
    for (position, to) in &moved {
        position.set(*to);
    }
    for (pull, distance) in &pulled {
        pull.set(*distance);
    }
    for (told, size) in &sizes {
        told.set(*size);
    }
    told.retain(|(signal, is)| signal.is_alive() && signal.get_untracked() != *is);
    for (signal, is) in &told {
        signal.set(*is);
    }
    let is_silent = moved.is_empty() && pulled.is_empty() && sizes.is_empty() && told.is_empty();
    tell_selections() || !is_silent
}

pub(crate) fn scroll_at(scene: &Scene, x: f32, y: f32, dx: f32, dy: f32) -> bool {
    let axis = Axis::dominant(dx, dy);
    let (by, now) = (axis.component(dx, dy), clock::now());
    let (pane, goes_on) = with(|host| {
        let of_run = host.pane_of_run(axis, [x, y], now);
        let pane = of_run.or_else(|| {
            let pane = host.pane_around(host.node_at(scene, x, y))?;
            host.wheel_target(pane, axis, by)
        });
        let element = pane.and_then(|pane| host.panes[pane].node);
        host.pointers.wheel = element.map(|node| WheelRun {
            element: host.node_ref(node),
            axis,
            pointer: [x, y],
            last: now,
        });
        (pane, of_run.is_some())
    });
    let Some(pane) = pane else { return false };
    if !goes_on {
        press_outside(scene, [x, y]);
    }
    with(|host| host.scroll(pane, by))
}

pub(crate) fn advance_inertia(dt: f32, now: f64) -> bool {
    with(|host| host.advance_inertia(dt, Some(now)))
}

pub(crate) fn needs_inertia_frames() -> bool {
    with(|host| host.needs_inertia_frames())
}

/// Scrolls the element bound to `position` by inertia, starting at `speed` points per second.
pub fn fling(position: Signal<f64>, speed: f32) {
    unbake();
    with(|host| {
        let tied = |pane: &&mut Pane| pane.way.position == Some(position);
        if let Some(pane) = host.panes.all.iter_mut().find(tied) {
            pane.way.momentum.start(speed);
            pane.way.released_at = Some(f64::INFINITY);
        }
    });
}

pub(crate) fn advance_inertia_by(dt: f32) -> bool {
    with(|host| host.advance_inertia(dt, None))
}

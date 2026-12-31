//! Scroll offsets, moved by a wheel, a finger, inertia or the app.

use std::time::{Duration, Instant};

use aratu_layout::Axis;
use aratu_reactive::{Signal, batch};
use aratu_scene::Scene;
use smallvec::SmallVec;

use super::baking::unbake;
use super::fields::selection::tell_selections;
use super::gestures::handlers::press_outside;
use super::less_motion::is_asked;
use super::nodes::NodeRef;
use super::panes::Pane;
use super::pictures::states::tell_states;
use super::sketches::tell_densities;
use super::text_input::tell_blurs;
use super::way::{BOTH_AXES, Way};
use super::{Host, read, with};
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
        let goes_on = run.pointer == pointer
            && now.saturating_duration_since(run.last) < WHEEL_PAUSE
            && self.is_alive(run.element);
        let pane = self
            .panes
            .of_node
            .get(run.element.node)
            .filter(|_| goes_on)?;
        let current = &self.panes[pane];
        let is_along = run.axis == axis || current.across.is_some();
        (is_along && !current.is_exiting).then_some(pane)
    }

    pub(super) fn scroll(&mut self, pane: usize, axis: Axis, by: f32) -> bool {
        let way = self.panes[pane].way_along_mut(axis);
        let has_moved = way.is_some_and(|way| way.go(by));
        self.place_again_if(pane, has_moved)
    }

    pub(super) fn viewport_along(&self, index: usize, axis: Axis) -> f32 {
        self.panes[index].node.map_or(0.0, |node| {
            let frame = self.nodes.frames[node];
            axis.component(frame.w, frame.h)
        })
    }

    pub(super) fn drag_by(&mut self, index: usize, axis: Axis, by: f32) -> bool {
        let viewport = self.viewport_along(index, axis);
        let way = self.panes[index].way_along_mut(axis);
        let has_moved = way.is_some_and(|way| way.drag(by, viewport));
        self.place_again_if(index, has_moved)
    }

    pub(super) fn scroll_to(&mut self, pane: usize, axis: Axis, to: f64) {
        let way = self.panes[pane].way_along_mut(axis);
        if let Some(way) = way
            && way.go_to(to)
        {
            if way.sought.is_some() {
                self.lists.searching.push(pane);
            }
            self.place_again(pane);
        }
    }

    #[cold]
    pub(super) fn end_search(&mut self) {
        for pane in self.lists.searching.drain(..) {
            let ways = self.panes.all[pane].ways_mut();
            ways.for_each(|way| way.sought = None);
        }
    }

    fn send_to_top(&mut self) {
        if let Some(index) = self.largest_in_sight() {
            self.send(index, Axis::Vertical, f64::MIN);
        }
    }

    fn send(&mut self, index: usize, axis: Axis, to: f64) {
        let viewport = self.viewport_along(index, axis);
        let Some(way) = self.panes[index].way_along_mut(axis) else {
            return;
        };
        if is_asked() {
            way.jump_and_tell(to);
        } else {
            way.glide_to(to, viewport);
        }
        if way.sought.is_some() {
            self.lists.searching.push(index);
        }
        self.place_again(index);
    }

    fn pane_bound_to(&self, position: Signal<f64>) -> Option<(usize, Axis)> {
        let mut panes = self.panes.all.iter().enumerate();
        panes.find_map(|(index, pane)| {
            let way = pane.ways().find(|way| way.position == Some(position))?;
            Some((index, way.axis))
        })
    }

    fn send_to(&mut self, position: Signal<f64>, to: f64) -> bool {
        let bound = self.pane_bound_to(position);
        if let Some((index, axis)) = bound {
            self.send(index, axis, to);
        }
        bound.is_some()
    }

    // A position of zero at first is the start of the content, wherever that is.
    pub(super) fn open_at(&mut self, pane: usize, axis: Axis, to: f64) {
        if let Some(way) = self.panes[pane].way_along_mut(axis) {
            let start = way.travel.least;
            let has_moved = way.go_to(if to == 0.0 { start } else { to });
            way.published_offset = to;
            if way.sought.is_some() {
                self.lists.searching.push(pane);
            }
            self.place_again_if(pane, has_moved);
        }
    }

    pub(super) fn lock_scroll(&mut self, index: usize, is_locked: bool) {
        self.panes[index].is_locked = is_locked;
        if is_locked {
            self.let_go_of(index);
            self.end_glide(index);
            for axis in BOTH_AXES {
                if let Some(way) = self.panes[index].way_along_mut(axis) {
                    way.momentum.stop();
                }
                self.release_edge(index, axis, 0.0);
            }
        }
    }

    fn changed_positions(&mut self) -> SmallVec<[(Signal<f64>, f64); 2]> {
        let mut changed = SmallVec::new();
        for index in &self.panes.followed {
            if self.motions.glides.iter().any(|glide| glide.pane == *index) {
                continue;
            }
            let ways = self.panes.all[*index].ways_mut();
            let moved = ways.filter(|way| way.published_offset != way.scrolled);
            moved.for_each(|way| {
                if let Some(position) = way.position {
                    way.published_offset = way.scrolled;
                    changed.push((position, way.scrolled));
                }
            });
        }
        changed
    }

    pub(super) fn release_edge(&mut self, index: usize, axis: Axis, speed: f32) -> bool {
        let viewport = self.viewport_along(index, axis);
        let way = self.panes[index].way_along_mut(axis);
        way.is_some_and(|way| way.release_edge(speed, viewport))
    }
}

pub(super) fn publish_signals(is_placed: bool) -> bool {
    let (moved, pulled, sizes, mut told, has_rare_news) = with(|host| {
        let mut told = host.changed_focus_signals();
        if is_placed {
            host.push_edges_near(&mut told);
        }
        let (moved, sizes) = (host.changed_positions(), host.changed_sizes());
        let has_rare_news = host.fields.has_news() || host.pictures.has_news();
        (moved, host.changed_pulls(), sizes, told, has_rare_news)
    });
    match moved.as_slice() {
        [] => {}
        [(position, to)] => position.set(*to),
        several => batch(|| {
            for (position, to) in several {
                position.set(*to);
            }
        }),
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
    (has_rare_news && tell_rare_news()) || !is_silent
}

#[cold]
fn tell_rare_news() -> bool {
    let has_pictures = read(|host| host.pictures.has_news());
    let has_blurred = tell_blurs();
    tell_densities();
    tell_states();
    tell_selections() || has_blurred || has_pictures
}

pub(crate) fn scroll_at(scene: &Scene, x: f32, y: f32, dx: f32, dy: f32) -> bool {
    let axis = Axis::dominant(dx, dy);
    let [by, aside] = [axis, axis.other()].map(|axis| axis.component(dx, dy));
    let now = clock::now();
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
    with(|host| {
        let mut go = |axis: Axis, by: f32| {
            let by = host.turned_along(pane, axis, by);
            host.scroll(pane, axis, by)
        };
        go(axis, by) | go(axis.other(), aside)
    })
}

pub(crate) fn advance_inertia(dt: f32, now: Option<f64>) -> bool {
    let is_still = |host: &Host| {
        let mut panes = host.panes.scrollers.iter();
        panes.all(|pane| host.panes[*pane].ways().all(Way::is_at_rest))
    };
    !read(is_still) && with(|host| host.advance_inertia(dt, now))
}

pub(crate) fn needs_inertia_frames() -> bool {
    read(Host::needs_inertia_frames)
}

/// Scrolls the element bound to `position` by inertia, starting at `speed` points per second.
pub fn fling(position: Signal<f64>, speed: f32) {
    unbake();
    with(|host| {
        let mut ways = host.panes.all.iter_mut().flat_map(Pane::ways_mut);
        if let Some(way) = ways.find(|way| way.position == Some(position)) {
            way.momentum.start(speed, speed.abs());
            way.released_at = Some(f64::INFINITY);
        }
    });
}

/// Scrolls the largest of what scrolls down in sight to its start, as a tap on the status bar of an
/// iPhone and a second one on a tab of `tab_view` do.
pub fn scroll_to_top() {
    unbake();
    with(Host::send_to_top);
}

/// Scrolls the element bound to `position` to an offset, fast at first and slower as it gets there,
/// where `position.set` is there at once. Past the end is the end: `scroll_to(position, f64::MAX)`.
pub fn scroll_to(position: Signal<f64>, to: f64) {
    unbake();
    let is_shown = with(|host| host.send_to(position, to));
    if !is_shown {
        position.set(to);
    }
}

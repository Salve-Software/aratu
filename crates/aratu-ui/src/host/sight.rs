//! Signals that tell whether an element is on the screen.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use aratu_reactive::Signal;
use aratu_scene::{LayerId, Placement, Rect, Scene};

use super::nodes::NodeRef;
use super::{Host, read};
#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::clock;
use crate::element_ref::ElementRef;

const ROUNDING: f32 = 0.001;

// Only `watch` changes it, so the linker finds it false in an app that does not call that, and leaves
// out all that is asked for here.
static IS_ANY_WATCHED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static WATCHES: RefCell<Vec<SightWatch>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy)]
pub(crate) struct SightWatch {
    pub(crate) element: ElementRef,
    pub(crate) least: f32,
    pub(crate) is_in_sight: Signal<bool>,
}

impl SightWatch {
    fn is_alive(&self) -> bool {
        self.element.is_alive() && self.is_in_sight.is_alive()
    }

    fn is_reached_by(&self, share: f32) -> bool {
        share > 0.0 && share >= self.least - ROUNDING
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&WATCHES, Vec::new());
}

pub(crate) fn watch(watch: SightWatch) {
    IS_ANY_WATCHED.store(true, Ordering::Relaxed);
    WATCHES.with_borrow_mut(|watches| watches.push(watch));
    super::rest::note_change();
}

fn is_any_watched() -> bool {
    IS_ANY_WATCHED.load(Ordering::Relaxed)
}

pub(super) fn tell_sight(scene: &Scene) -> bool {
    is_any_watched() && tell_watched(scene)
}

#[cold]
#[inline(never)]
fn tell_watched(scene: &Scene) -> bool {
    let now = clock::now();
    let watches = WATCHES.with_borrow_mut(|watches| {
        watches.retain(SightWatch::is_alive);
        watches.clone()
    });
    let seen = read(|host| {
        let watches = watches.into_iter();
        let seen = watches.map(|watch| (watch.is_in_sight, host.is_seen(scene, &watch, now)));
        seen.collect::<Vec<_>>()
    });
    let news = seen.into_iter();
    let news = news.filter(|(signal, is_seen)| signal.get_untracked() != *is_seen);
    let news: Vec<_> = news.collect();
    for (signal, is_seen) in &news {
        signal.set(*is_seen);
    }
    !news.is_empty()
}

pub(crate) fn is_coasting(target: NodeRef) -> bool {
    read(|host| {
        let pane = host.is_there(target).then(|| host.pane_of(target.node));
        let outward = |pane: &usize| (*pane != 0).then(|| host.panes[*pane].parent);
        let mut around = std::iter::successors(pane, outward);
        around.any(|pane| host.has_inertia(pane))
    })
}

fn visible_share(place: &Placement, rect: Rect, window: Rect) -> f32 {
    let [x, y] = place.offset;
    let whole = place.transform.bounds(rect.at(rect.x + x, rect.y + y));
    let seen = place.visible_bounds(rect);
    let seen = seen.and_then(|seen| seen.intersection(window));
    seen.map_or(0.0, |seen| (seen.w * seen.h) / (whole.w * whole.h))
}

impl Host {
    fn is_seen(&self, scene: &Scene, watch: &SightWatch, now: Instant) -> bool {
        let Some(node) = self.watched_node(watch) else {
            return false;
        };
        let pane = self.pane_of(node);
        let (place, rect) = match self.places_on_track(scene, node, pane, now) {
            Some((places, rect)) => (places[0], rect),
            None => (self.panes[pane].place, self.nodes.frames[node]),
        };
        watch.is_reached_by(visible_share(&place, rect, self.window_rect()))
    }

    fn watched_node(&self, watch: &SightWatch) -> Option<usize> {
        let target = watch.element.target()?;
        let frame = self.nodes.frames.get(target.node)?;
        let has_area = frame.w > 0.0 && frame.h > 0.0;
        (has_area && self.is_there(target)).then_some(target.node)
    }

    fn window_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.view.0, self.view.1)
    }

    // The panes that a track moves are where it ends, and only their layers know where they are.
    fn places_on_track<'a>(
        &self,
        scene: &'a Scene,
        node: usize,
        pane: usize,
        now: Instant,
    ) -> Option<(&'a [Placement], Rect)> {
        let layer = self.first_layer_around(pane)?;
        let track = scene[layer].track()?;
        if track.is_over(now) {
            return None;
        }
        let ([left, top], frame) = (self.panes.corner_of(layer), self.nodes.frames[node]);
        let rect = frame.at(frame.x - left, frame.y - top);
        Some((scene[layer].placements_from(now), rect))
    }

    fn first_layer_around(&self, pane: usize) -> Option<LayerId> {
        let outward = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        let mut around = std::iter::successors(Some(pane), outward);
        around.find_map(|pane| self.panes[pane].layers.first)
    }

    pub(super) fn wake_as_sight_changes(&mut self, scene: &Scene, now: Instant) {
        if is_any_watched() {
            let next = self.next_change_of_sight(scene, now);
            self.rest.until = self.rest.until.into_iter().chain(next).min();
        }
    }

    #[cold]
    #[inline(never)]
    fn next_change_of_sight(&self, scene: &Scene, now: Instant) -> Option<Instant> {
        let window = self.window_rect();
        WATCHES.with_borrow(|watches| {
            let watches = watches.iter().filter(|watch| watch.is_alive());
            let changes = watches.filter_map(|watch| {
                let node = self.watched_node(watch)?;
                let pane = self.pane_of(node);
                let (places, rect) = self.places_on_track(scene, node, pane, now)?;
                let was_seen = watch.is_in_sight.get_untracked();
                let is_other = |place: &Placement| {
                    watch.is_reached_by(visible_share(place, rect, window)) != was_seen
                };
                let step = scene[self.first_layer_around(pane)?].track()?.step();
                let at = places.iter().position(is_other)?;
                Some(now + step * at as u32)
            });
            changes.min()
        })
    }
}

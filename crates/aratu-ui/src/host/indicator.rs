//! A noninteractive thumb in a layer above the scrolling content, there while that moves.

use std::cell::Cell;
use std::time::{Duration, Instant};

use aratu_layout::Axis;
use aratu_scene::{LayerId, Placement, QuadId, QuadStyle, Rect, Rgba, Scene, Track};

use super::panes::Pane;
use super::placing::snap;
use super::{Host, with};
use crate::clock;

const INSET: f32 = 2.0;
const WIDTH: f32 = 3.0;
const MIN_LENGTH: f32 = 18.0;
/// How long a thumb is in sight after the content stopped, and when there is something to scroll.
const STAY: Duration = Duration::from_millis(300);
const FIRST_STAY: Duration = Duration::from_millis(1_200);
const FADE: Duration = Duration::from_millis(250);

/// The thumb, how far the content was scrolled when it was last placed, and until when it stays.
pub(super) struct Indicator {
    pub(super) layer: LayerId,
    quad: QuadId,
    scrolled: Cell<Option<f64>>,
    until: Cell<Option<Instant>>,
}

impl Indicator {
    pub(super) fn new(scene: &mut Scene, layer: LayerId, color: Rgba) -> Self {
        scene[layer].set_hit_testable(false);
        let style = QuadStyle::fill(color).radius(WIDTH / 2.0);
        let quad = scene[layer].quads.insert(Rect::default(), style);
        Self {
            layer,
            quad,
            scrolled: Cell::new(None),
            until: Cell::new(None),
        }
    }

    /// Comes into sight, for a while from `now` on, if the content is not where it was.
    pub(super) fn follow(&self, pane: &Pane, now: Instant) {
        let scrolled = Some(pane.scrolled + pane.pull());
        if pane.extent > 0.0 && self.scrolled.get() != scrolled {
            let first = self.scrolled.replace(scrolled).is_none();
            let stay = if first { FIRST_STAY } else { STAY };
            self.until.set(Some(now + stay));
        }
    }

    /// Goes out of sight little by little if it has been there for long enough.
    fn fade(&self, scene: &mut Scene, now: Instant) {
        if self.until.get().is_none_or(|until| until > now) {
            return;
        }
        self.until.set(None);
        let place = scene[self.layer].placement();
        let gone = Placement {
            opacity: 0.0,
            ..place
        };
        scene.play_track(self.layer, Track::new(now, FADE, [place, gone]));
    }

    pub(super) fn place(&self, scene: &mut Scene, pane: &Pane, viewport: Rect, scale: f32) {
        self.follow(pane, clock::now());
        let place = self.placement(pane, viewport, scale);
        let layer = &mut scene[self.layer];
        if layer.track().is_none() || layer.placement() != place {
            layer.place(place);
        }
        let rect = thumb(pane.axis, viewport, pane.scrolled, pane.extent);
        layer
            .quads
            .set_rect(self.quad, snap(rect.at(0.0, 0.0), scale));
    }

    /// Where the thumb goes beside a viewport, in its pane's fade, transform and clip.
    pub(super) fn placement(&self, pane: &Pane, viewport: Rect, scale: f32) -> Placement {
        let rect = thumb(pane.axis, viewport, pane.scrolled, pane.extent);
        let edge = |value: f32| (value * scale).round() / scale;
        let place = pane.placement();
        Placement {
            offset: [edge(rect.x), edge(rect.y)],
            opacity: self.until.get().map_or(0.0, |_| place.opacity),
            ..place
        }
    }
}

impl Host {
    /// Has a scroll element show how far it went, over all that is in it.
    pub(super) fn add_indicator(&mut self, scene: &mut Scene, pane: usize, color: Rgba) {
        let layer = scene.insert_layer(self.top_of(scene, pane));
        self.panes.of_layer.insert(layer, pane);
        self.panes[pane].indicator = Some(Indicator::new(scene, layer, color));
    }

    fn thumbs(&self) -> impl Iterator<Item = &Indicator> {
        let panes = self.panes.order.iter();
        panes.filter_map(|pane| self.panes[*pane].indicator.as_ref())
    }

    /// When some thumb has been in sight for long enough.
    pub(super) fn thumb_due(&self) -> Option<Instant> {
        self.thumbs().filter_map(|thumb| thumb.until.get()).min()
    }

    pub(super) fn fade_thumbs(&self, scene: &mut Scene, now: Instant) {
        self.thumbs().for_each(|thumb| thumb.fade(scene, now));
    }

    /// Brings every thumb back into sight with the next flush, as if its content had moved.
    #[cfg(test)]
    pub(super) fn show_thumbs(&mut self) {
        self.thumbs().for_each(|thumb| thumb.scrolled.set(None));
        self.due.scroll = true;
    }
}

fn thumb(axis: Axis, viewport: Rect, position: f64, extent: f64) -> Rect {
    let size = axis.component(viewport.w, viewport.h);
    let breadth = axis.component(viewport.h, viewport.w);
    let track = size - 2.0 * INSET;
    if extent <= 0.0 || track <= 0.0 || breadth < WIDTH + 2.0 * INSET {
        return Rect::default();
    }
    let fraction = f64::from(size) / (f64::from(size) + extent);
    let length = (track * fraction as f32).max(MIN_LENGTH).min(track);
    let travel = (track - length) * (position / extent) as f32;
    let start = INSET + travel;
    let edge = breadth - WIDTH - INSET;
    match axis {
        Axis::Vertical => Rect::new(viewport.x + edge, viewport.y + start, WIDTH, length),
        Axis::Horizontal => Rect::new(viewport.x + start, viewport.y + edge, length, WIDTH),
    }
}

/// When a scroll indicator has been in sight for long enough.
pub(crate) fn thumb_due() -> Option<Instant> {
    with(|host| host.thumb_due())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumb_reaches_both_ends_of_the_inset_track() {
        let view = Rect::new(10.0, 20.0, 80.0, 100.0);
        assert_eq!(
            thumb(Axis::Vertical, view, 0.0, 100.0),
            Rect::new(85.0, 22.0, 3.0, 48.0)
        );
        assert_eq!(
            thumb(Axis::Vertical, view, 100.0, 100.0),
            Rect::new(85.0, 70.0, 3.0, 48.0)
        );
        assert_eq!(
            thumb(Axis::Horizontal, view, 5000.0, 5000.0),
            Rect::new(70.0, 115.0, 18.0, 3.0)
        );
    }

    #[test]
    fn a_thumb_never_outgrows_a_small_viewport() {
        let view = Rect::new(0.0, 0.0, 50.0, 10.0);
        assert_eq!(thumb(Axis::Vertical, view, 0.0, 100.0).h, 6.0);
        assert_eq!(thumb(Axis::Vertical, view, 0.0, 0.0), Rect::default());
        assert_eq!(
            thumb(Axis::Horizontal, Rect::default(), 0.0, 5.0),
            Rect::default()
        );
    }
}

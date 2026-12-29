//! Scroll indicators.

use std::cell::Cell;
use std::time::{Duration, Instant};

use aratu_layout::Axis;
use aratu_scene::{LayerId, Placement, QuadId, QuadStyle, Rect, Rgba, Scene, Track};

use super::Host;
use super::flush::snap;
use super::mirror::mirrored_in;
use super::panes::Pane;
use super::way::Way;
use crate::clock;

const THUMB_INSET: f32 = 2.0;
const THUMB_WIDTH: f32 = 3.0;
const MIN_THUMB_LENGTH: f32 = 18.0;
const VISIBLE_DURATION: Duration = Duration::from_millis(300);
const INITIAL_DURATION: Duration = Duration::from_millis(1_200);
const FADE_DURATION: Duration = Duration::from_millis(250);

pub(super) struct Indicator {
    pub(super) layer: LayerId,
    quad: QuadId,
    scrolled: Cell<Option<f64>>,
    until: Cell<Option<Instant>>,
}

impl Indicator {
    pub(super) fn new(scene: &mut Scene, layer: LayerId, color: Rgba) -> Self {
        scene[layer].set_hit_testable(false);
        let style = QuadStyle::fill(color).radius(THUMB_WIDTH / 2.0);
        let quad = scene[layer].quads.insert(Rect::default(), style);
        Self {
            layer,
            quad,
            scrolled: Cell::new(None),
            until: Cell::new(None),
        }
    }

    fn recolor(&self, scene: &mut Scene, color: Rgba) {
        let style = QuadStyle::fill(color).radius(THUMB_WIDTH / 2.0);
        scene[self.layer].quads.set_style(self.quad, style);
    }

    pub(super) fn follow(&self, (pane, way): (&Pane, &Way), now: Instant) {
        let shift = pane.shift_of_content()[way.axis as usize];
        let scrolled = Some(way.base + shift);
        if way.travel.is_any() && self.scrolled.get() != scrolled {
            let first = self.scrolled.replace(scrolled).is_none();
            let stay = if first {
                INITIAL_DURATION
            } else {
                VISIBLE_DURATION
            };
            self.until.set(Some(now + stay));
        }
    }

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
        scene.play_track(self.layer, Track::new(now, FADE_DURATION, [place, gone]));
    }

    pub(super) fn placement(
        &self,
        (pane, way): (&Pane, &Way),
        (viewport, is_mirrored): (Rect, bool),
        scale: f32,
    ) -> Placement {
        let rect = thumb_of(pane, way, viewport);
        let rect = if is_mirrored {
            mirrored_in(viewport, rect)
        } else {
            rect
        };
        let edge = |value: f32| (value * scale).round() / scale;
        let place = pane.placement([0.0, 0.0]);
        Placement {
            offset: [edge(rect.x), edge(rect.y)],
            opacity: self.until.get().map_or(0.0, |_| place.opacity),
            ..place
        }
    }
}

pub(super) fn place_thumb(
    scene: &mut Scene,
    (pane, way): (&Pane, &Way),
    (viewport, is_mirrored): (Rect, bool),
    scale: f32,
) {
    let Some(thumb) = &way.indicator else {
        return;
    };
    thumb.follow((pane, way), clock::now());
    let place = thumb.placement((pane, way), (viewport, is_mirrored), scale);
    let layer = &mut scene[thumb.layer];
    if layer.track_by(clock::now).is_none() || layer.placement() != place {
        layer.place(place);
    }
    let rect = thumb_of(pane, way, viewport).at(0.0, 0.0);
    layer.quads.set_rect(thumb.quad, snap(rect, scale));
}

impl Host {
    pub(super) fn renew_indicators(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        [color, across]: [Option<Rgba>; 2],
    ) {
        let axis = self.panes[pane].way.axis;
        self.renew_indicator(scene, (pane, axis), color);
        self.renew_indicator(scene, (pane, axis.other()), across);
    }

    fn renew_indicator(
        &mut self,
        scene: &mut Scene,
        (pane, axis): (usize, Axis),
        color: Option<Rgba>,
    ) {
        let Some(way) = self.panes[pane].way_along_mut(axis) else {
            return;
        };
        match (color, way.indicator.take()) {
            (Some(color), Some(thumb)) => {
                thumb.recolor(scene, color);
                way.indicator = Some(thumb);
            }
            (Some(color), None) => {
                let layer = self.insert_layer_over(scene, pane);
                self.give_layer(layer, pane);
                let thumb = Indicator::new(scene, layer, color);
                if let Some(way) = self.panes[pane].way_along_mut(axis) {
                    way.indicator = Some(thumb);
                }
            }
            (None, Some(thumb)) => self.remove_layer(scene, thumb.layer),
            (None, None) => {}
        }
    }

    fn indicators(&self) -> impl Iterator<Item = &Indicator> {
        let panes = self.panes.followed.iter();
        let ways = panes.flat_map(|pane| self.panes[*pane].ways());
        ways.filter_map(|way| way.indicator.as_ref())
    }

    pub(super) fn next_indicator_fade(&self) -> Option<Instant> {
        self.indicators()
            .filter_map(|thumb| thumb.until.get())
            .min()
    }

    pub(super) fn fade_indicators(&self, scene: &mut Scene, now: Instant) -> Option<Instant> {
        let next = self.indicators().filter_map(|thumb| {
            thumb.fade(scene, now);
            thumb.until.get()
        });
        next.min()
    }

    // Places nothing else, so that what was not placed again is still where it was.
    #[cfg(test)]
    pub(super) fn show_indicators(&self, scene: &mut Scene) {
        let scale = self.view.2;
        for pane in &self.panes.followed {
            let pane = &self.panes[*pane];
            let frame = pane.node.map(|node| self.stretched_box(node, scale));
            let ([x, y], frame) = (
                self.panes[pane.parent].place.offset,
                frame.unwrap_or_default(),
            );
            for way in pane.ways() {
                if let Some(thumb) = &way.indicator {
                    thumb.scrolled.set(None);
                }
                let view = frame.at(frame.x + x, frame.y + y);
                let is_mirrored = pane.node.is_some_and(|node| self.is_mirrored(node));
                place_thumb(scene, (pane, way), (view, is_mirrored), scale);
            }
        }
    }
}

// Two of them leave the corner where they would meet.
fn thumb_of(pane: &Pane, way: &Way, viewport: Rect) -> Rect {
    let [before, mut after] = way.content_insets;
    let shows = |other: &Way| other.travel.is_any() && other.indicator.is_some();
    if pane.way_along(way.axis.other()).is_some_and(shows) {
        after += THUMB_WIDTH + THUMB_INSET;
    }
    let Rect { x, y, w, h } = viewport;
    let open = match way.axis {
        Axis::Horizontal => Rect::new(x + before, y, w - before - after, h),
        Axis::Vertical => Rect::new(x, y + before, w, h - before - after),
    };
    let travel = way.travel;
    thumb_rect(way.axis, open, way.scrolled - travel.least, travel.length())
}

fn thumb_rect(axis: Axis, viewport: Rect, position: f64, extent: f64) -> Rect {
    let size = axis.component(viewport.w, viewport.h);
    let breadth = axis.component(viewport.h, viewport.w);
    let track = size - 2.0 * THUMB_INSET;
    if extent <= 0.0 || track <= 0.0 || breadth < THUMB_WIDTH + 2.0 * THUMB_INSET {
        return Rect::default();
    }
    let fraction = f64::from(size) / (f64::from(size) + extent);
    let length = (track * fraction as f32).max(MIN_THUMB_LENGTH).min(track);
    let travel = (track - length) * (position / extent) as f32;
    let start = THUMB_INSET + travel;
    let edge = breadth - THUMB_WIDTH - THUMB_INSET;
    match axis {
        Axis::Vertical => Rect::new(viewport.x + edge, viewport.y + start, THUMB_WIDTH, length),
        Axis::Horizontal => Rect::new(viewport.x + start, viewport.y + edge, length, THUMB_WIDTH),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumb_reaches_both_ends_of_the_inset_track() {
        let view = Rect::new(10.0, 20.0, 80.0, 100.0);
        assert_eq!(
            thumb_rect(Axis::Vertical, view, 0.0, 100.0),
            Rect::new(85.0, 22.0, 3.0, 48.0)
        );
        assert_eq!(
            thumb_rect(Axis::Vertical, view, 100.0, 100.0),
            Rect::new(85.0, 70.0, 3.0, 48.0)
        );
        assert_eq!(
            thumb_rect(Axis::Horizontal, view, 5000.0, 5000.0),
            Rect::new(70.0, 115.0, 18.0, 3.0)
        );
    }

    #[test]
    fn a_thumb_never_outgrows_a_small_viewport() {
        let view = Rect::new(0.0, 0.0, 50.0, 10.0);
        assert_eq!(thumb_rect(Axis::Vertical, view, 0.0, 100.0).h, 6.0);
        assert_eq!(thumb_rect(Axis::Vertical, view, 0.0, 0.0), Rect::default());
        assert_eq!(
            thumb_rect(Axis::Horizontal, Rect::default(), 0.0, 5.0),
            Rect::default()
        );
    }
}

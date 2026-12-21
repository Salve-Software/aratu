//! A noninteractive thumb in a layer above the scrolling content.

use super::{Axis, Pane, snap};
use aratu_scene::{LayerId, Placement, QuadId, QuadStyle, Rect, Rgba, Scene};

const INSET: f32 = 2.0;
const WIDTH: f32 = 3.0;
const MIN_LENGTH: f32 = 18.0;

pub(super) struct Indicator {
    pub(super) layer: LayerId,
    quad: QuadId,
}

impl Indicator {
    pub(super) fn new(scene: &mut Scene, layer: LayerId, color: Rgba) -> Self {
        scene[layer].set_hit_testable(false);
        let style = QuadStyle::fill(color).radius(WIDTH / 2.0);
        let quad = scene[layer].quads.insert(Rect::default(), style);
        Self { layer, quad }
    }

    pub(super) fn place(&self, scene: &mut Scene, pane: &Pane, viewport: Rect, scale: f32) {
        let layer = &mut scene[self.layer];
        layer.place(self.placement(pane, viewport, scale));
        let rect = thumb(pane.axis, viewport, pane.scrolled, pane.extent);
        layer
            .quads
            .set_rect(self.quad, snap(rect.at(0.0, 0.0), scale));
    }

    /// Where the thumb goes beside a viewport, in its pane's fade, transform and clip.
    pub(super) fn placement(&self, pane: &Pane, viewport: Rect, scale: f32) -> Placement {
        let rect = thumb(pane.axis, viewport, pane.scrolled, pane.extent);
        let edge = |value: f32| (value * scale).round() / scale;
        Placement {
            offset: [edge(rect.x), edge(rect.y)],
            ..pane.placement()
        }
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

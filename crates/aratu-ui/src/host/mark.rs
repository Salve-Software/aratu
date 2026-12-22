//! The line around the element an assistive technology is on, for a system that cannot draw it.

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};

use super::Host;
use super::nodes::NodeRef;
use super::placing::snap;

const RADIUS: f32 = 2.0;

#[derive(Default)]
pub(super) struct Mark {
    around: Option<(NodeRef, Rgba, f32)>,
    drawn: Option<(LayerId, QuadId)>,
}

impl Host {
    /// Has a line of this width drawn around an element, and no other; of no width, around none.
    pub(super) fn mark(&mut self, target: NodeRef, color: Rgba, width: f32) {
        self.reading.mark.around = (width > 0.0).then_some((target, color, width));
    }

    /// Puts the line around its element, above everything, on the way the element's pane goes.
    pub(super) fn place_mark(&mut self, scene: &mut Scene, scale: f32) {
        if self.reading.mark.around.is_none() && self.reading.mark.drawn.is_none() {
            return;
        }
        let (layer, quad) = *self.reading.mark.drawn.get_or_insert_with(|| {
            let layer = scene.push_layer();
            scene[layer].set_hit_testable(false);
            let hidden = QuadStyle::fill(Rgba::TRANSPARENT);
            (layer, scene[layer].quads.insert(Rect::default(), hidden))
        });
        let around = self
            .reading
            .mark
            .around
            .filter(|(target, ..)| self.holds(*target) && !self.parents_free(target.node));
        let Some((target, color, width)) = around else {
            scene[layer].quads.set_rect(quad, Rect::default());
            return;
        };
        let line = QuadStyle::fill(Rgba::TRANSPARENT).radius(RADIUS);
        let frame = snap(self.nodes.frames[target.node], scale);
        scene[layer].quads.set_rect(quad, frame);
        scene[layer]
            .quads
            .set_style(quad, line.border(width, color));
        let Some(guide) = self.panes[self.pane_around(target.node)].layers.first else {
            return;
        };
        match scene[guide].track().cloned() {
            Some(track) if scene[layer].track().is_some_and(|on| on.is_same(&track)) => {}
            Some(track) => scene.play_track(layer, track),
            None => {
                let place = scene[guide].placement();
                scene[layer].place(place);
            }
        }
    }
}

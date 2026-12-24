//! The outline around the element with the accessibility focus, on systems that do not draw it.

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};

use super::Host;
use super::flush::snap_from;
use super::nodes::NodeRef;

const RADIUS: f32 = 2.0;

#[derive(Default)]
pub(super) struct FocusRing {
    around: Option<(NodeRef, Rgba, f32)>,
    drawn: Option<(LayerId, QuadId)>,
}

impl Host {
    pub(super) fn set_focus_ring(&mut self, target: NodeRef, color: Rgba, width: f32) {
        self.accessibility.focus_ring.around = (width > 0.0).then_some((target, color, width));
    }

    pub(super) fn place_focus_ring(&mut self, scene: &mut Scene, scale: f32) {
        if self.accessibility.focus_ring.around.is_none()
            && self.accessibility.focus_ring.drawn.is_none()
        {
            return;
        }
        let (layer, quad) = *self.accessibility.focus_ring.drawn.get_or_insert_with(|| {
            let layer = scene.push_layer();
            scene[layer].set_hit_testable(false);
            let hidden = QuadStyle::fill(Rgba::TRANSPARENT);
            (layer, scene[layer].quads.insert(Rect::default(), hidden))
        });
        let around = self
            .accessibility
            .focus_ring
            .around
            .filter(|(target, ..)| self.is_alive(*target) && !self.is_removed(target.node));
        let Some((target, color, width)) = around else {
            scene[layer].quads.set_rect(quad, Rect::default());
            return;
        };
        let line = QuadStyle::fill(Rgba::TRANSPARENT).radius(RADIUS);
        let pane = self.pane_of(target.node);
        let frame = self.nodes.frames[target.node];
        let frame = snap_from(self.panes.corner(pane), frame, scale);
        scene[layer].quads.set_rect(quad, frame);
        scene[layer]
            .quads
            .set_style(quad, line.border(width, color));
        let Some(guide) = self.panes[pane].layers.first else {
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

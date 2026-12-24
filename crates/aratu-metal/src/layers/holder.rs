//! What puts a layer of the scene in its place: a container, inside another that cuts it where
//! there is a clip.

use std::time::Instant;

use aratu_scene::{Layer, Placement, Rect, Track};
use objc2::rc::Retained;
use objc2_quartz_core::CALayer;

use super::nodes::{is_empty, new_node, set_rect};
use super::placement::{NodePlacement, play_track, to_affine_transform, to_point};
use crate::slide;
use crate::tracks::Timing;

pub(super) type Along<'a> = Option<(&'a Track, Timing)>;

pub(super) struct Holder {
    clipper: Option<Retained<CALayer>>,
    clip: Rect,
    container: Retained<CALayer>,
    is_hung: bool,
    opacity: f32,
    stretch: [f32; 2],
    is_stretching: bool,
    placement: NodePlacement,
}

pub(super) struct PlaceChange {
    pub(super) is_moved: bool,
    pub(super) is_stretched: bool,
    pub(super) lift: f32,
}

impl Holder {
    pub(super) fn new(container: Retained<CALayer>) -> Self {
        Self {
            clipper: None,
            clip: Rect::default(),
            container,
            is_hung: false,
            opacity: 1.0,
            stretch: [0.0, 0.0],
            is_stretching: false,
            placement: NodePlacement::ORIGIN,
        }
    }

    pub(super) fn stretch(&self) -> [f32; 2] {
        self.stretch
    }

    #[cfg(test)]
    pub(super) fn position(&self) -> [f32; 2] {
        self.placement.position
    }

    // Goes there at once, also while what is around slides with the keyboard.
    pub(super) fn put(&mut self, place: &Placement, root: &CALayer) {
        self.clip_to(place.clip, root);
        self.move_to(NodePlacement::new(place, [0.0, 0.0]));
    }

    pub(super) fn hang(&mut self, root: &CALayer, depth: usize) {
        if !std::mem::replace(&mut self.is_hung, true) {
            self.set_depth(depth);
            root.addSublayer(self.outermost());
        }
    }

    pub(super) fn leave(&self) {
        self.outermost().removeFromSuperlayer();
    }

    pub(super) fn set_depth(&self, depth: usize) {
        self.outermost().setZPosition(depth as f64);
    }

    pub(super) fn sync(&mut self, layer: &mut Layer, root: &CALayer) -> PlaceChange {
        layer.take_native_view_change();
        let is_moved = layer.take_offset_change();
        let is_clipped = layer.take_clip_change();
        let lift = if is_clipped {
            self.sync_clip(layer, root)
        } else {
            0.0
        };
        if is_moved && self.opacity != layer.opacity() {
            self.opacity = layer.opacity();
            self.outermost().setOpacity(self.opacity);
        }
        if is_moved || is_clipped {
            let to = NodePlacement::new(&layer.placement(), [0.0, 0.0]);
            let before = self.move_to(to);
            slide::position_changed(&self.container, before.position, to.position);
        }
        let stretch = layer.stretch();
        PlaceChange {
            is_moved,
            is_stretched: std::mem::replace(&mut self.stretch, stretch) != stretch,
            lift,
        }
    }

    pub(super) fn play(&self, track: Option<&Track>, scale: f32) {
        let clipper = self.clipper.as_deref();
        play_track(&self.container, clipper, track, scale, [0.0; 2]);
    }

    // The way of a track that changes the size of what is inside; `None` if there was none before
    // either.
    pub(super) fn follow_stretch<'a>(&mut self, layer: &'a Layer, scale: f32) -> Option<Along<'a>> {
        let track = layer.track().filter(|track| {
            let stretches = |pair: &[Placement]| pair[0].stretch != pair[1].stretch;
            Instant::now() < track.end() && track.places().windows(2).any(stretches)
        });
        let was_stretching = std::mem::replace(&mut self.is_stretching, track.is_some());
        let along = track.map(|track| (track, Timing::of(track, scale)));
        (along.is_some() || was_stretching).then_some(along)
    }

    fn outermost(&self) -> &CALayer {
        self.clipper.as_deref().unwrap_or(&self.container)
    }

    fn sync_clip(&mut self, layer: &Layer, root: &CALayer) -> f32 {
        let clip = layer.clip();
        let before = self.clip_to(clip, root);
        let Some(clipper) = &self.clipper else {
            return 0.0;
        };
        slide::rect_changed(clipper, before, self.clip);
        clipper.setHidden(layer.track().is_none() && clip.is_some_and(is_empty));
        slide::lift_between(before, self.clip)
    }

    fn clip_to(&mut self, clip: Option<Rect>, root: &CALayer) -> Rect {
        if clip.is_none() && self.clipper.is_none() {
            return Rect::default();
        }
        if self.clipper.is_none() {
            self.clipper = Some(self.insert_clipper(root));
        }
        let now = clip.unwrap_or_default();
        if let Some(clipper) = &self.clipper {
            clipper.setMasksToBounds(clip.is_some());
            set_rect(clipper, now);
        }
        std::mem::replace(&mut self.clip, now)
    }

    fn insert_clipper(&self, root: &CALayer) -> Retained<CALayer> {
        let clipper = new_node();
        let container = &self.container;
        if self.is_hung {
            clipper.setZPosition(container.zPosition());
            container.setZPosition(0.0);
            root.addSublayer(&clipper);
        }
        clipper.setOpacity(container.opacity());
        container.setOpacity(1.0);
        clipper.addSublayer(container);
        clipper
    }

    fn move_to(&mut self, to: NodePlacement) -> NodePlacement {
        let before = std::mem::replace(&mut self.placement, to);
        if to.position != before.position {
            self.container.setPosition(to_point(to.position));
        }
        if to.transform != before.transform {
            let transform = to_affine_transform(to.transform);
            self.container.setAffineTransform(transform);
        }
        before
    }
}

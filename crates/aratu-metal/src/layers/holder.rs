//! What puts a layer of the scene in its place: a container, inside others that cut it where there
//! is a clip. A box alone in its layer is its own container, at a corner that is not that of the
//! layer.

use std::time::Instant;

use aratu_render::SyncStats;
use aratu_scene::{Clip, Layer, Placement, Rect, Track};
use objc2::rc::Retained;
use objc2_quartz_core::CALayer;

use super::corners::CornerLayers;
use super::layer_nodes::Resources;
use super::nodes::{new_node, set_rect};
use super::placement::{NodePlacement, is_turned, play_track, to_affine_transform, to_point};
use super::stack::Place;
use crate::slide;
use crate::tracks::{self, Timing};

pub(crate) type Along<'a> = Option<(&'a Track, Timing<'a>)>;

pub(super) struct Holder {
    clipper: Option<Retained<CALayer>>,
    corners: CornerLayers<Retained<CALayer>>,
    clip: Rect,
    container: Retained<CALayer>,
    corner: [f32; 2],
    place_in_stack: Option<Place>,
    level: usize,
    opacity: f32,
    stretch: [f32; 2],
    is_stretching: bool,
    origin: [f32; 2],
    pub(super) has_turned: bool,
    placement: NodePlacement,
}

pub(super) struct PlaceChange {
    pub(super) is_stretched: bool,
    pub(super) lift: f32,
    pub(super) begins_to_turn: bool,
}

pub(super) fn stretch_along(layer: &Layer, scale: f32) -> Along<'_> {
    let track = layer.track().filter(|track| {
        let stretches = |pair: &[Placement]| pair[0].stretch != pair[1].stretch;
        !track.is_over(Instant::now()) && track.places().windows(2).any(stretches)
    });
    track.map(|track| (track, Timing::of(track, scale)))
}

fn around_content<'a>(
    clipper: &'a CALayer,
    content: &'a CALayer,
) -> impl FnMut(Option<&Retained<CALayer>>) -> Retained<CALayer> + 'a {
    move |innermost| {
        let window = new_node();
        let around = innermost.map_or(clipper, |innermost| innermost);
        around.addSublayer(&window);
        window.addSublayer(content);
        window
    }
}

impl Holder {
    pub(super) fn new(container: Retained<CALayer>) -> Self {
        Self {
            clipper: None,
            corners: CornerLayers::default(),
            clip: Rect::default(),
            container,
            corner: [0.0, 0.0],
            place_in_stack: None,
            level: 0,
            opacity: 1.0,
            stretch: [0.0, 0.0],
            is_stretching: false,
            origin: [0.0, 0.0],
            has_turned: false,
            placement: NodePlacement::ORIGIN,
        }
    }

    pub(super) fn corner(&self) -> [f32; 2] {
        self.corner
    }

    #[cfg(test)]
    pub(super) fn position(&self) -> [f32; 2] {
        self.placement.position
    }

    // Goes there at once, also while what is around slides with the keyboard.
    pub(super) fn put(&mut self, place: &Placement) {
        self.clip_to(place.clip);
        if let Some(clipper) = &self.clipper {
            let clips = [place.clip.unwrap_or_default()];
            let insert = around_content(clipper, &self.container);
            self.corners.cut(&clips, None, insert);
        }
        self.move_to(place);
    }

    pub(super) fn insert_container(&mut self, place: &Placement) -> Retained<CALayer> {
        let inner = std::mem::replace(&mut self.container, new_node());
        let container = &self.container;
        tracks::stop_moves(&inner);
        if let Some(clipper) = &self.clipper {
            let around = self.corners.innermost().unwrap_or(clipper);
            around.addSublayer(container);
        } else {
            container.setOpacity(self.opacity);
            inner.setOpacity(1.0);
            self.take_place(&inner, container);
        }
        inner.setAffineTransform(to_affine_transform(NodePlacement::ORIGIN.transform));
        inner.setPosition(to_point(self.corner));
        self.corner = [0.0, 0.0];
        self.placement = NodePlacement::ORIGIN;
        self.move_to(place);
        self.container.clone()
    }

    pub(super) fn place_in_stack(&self) -> Option<Place> {
        self.place_in_stack
    }

    pub(super) fn set_place_in_stack(&mut self, place: Option<Place>) {
        self.place_in_stack = place;
    }

    pub(super) fn leave(&self) {
        self.outermost().removeFromSuperlayer();
    }

    pub(super) fn set_level(&mut self, level: usize) {
        if std::mem::replace(&mut self.level, level) != level {
            self.outermost().setZPosition(level as f64);
        }
    }

    pub(super) fn sync(
        &mut self,
        layer: &mut Layer,
        corner: [f32; 2],
        track_changed: bool,
        resources: &Resources<'_>,
        stats: &mut SyncStats,
    ) -> PlaceChange {
        layer.take_native_view_change();
        let is_moved = layer.take_offset_change();
        let is_clipped = layer.take_clip_change();
        let has_new_corner = std::mem::replace(&mut self.corner, corner) != corner;
        let lift = if is_clipped {
            self.sync_clip(layer)
        } else {
            0.0
        };
        if is_moved && self.opacity != layer.opacity() {
            self.opacity = layer.opacity();
            self.outermost().setOpacity(self.opacity);
        }
        if is_moved || is_clipped || has_new_corner {
            self.go_to(&layer.placement(), stats);
        }
        let track = layer.track();
        if track_changed || (has_new_corner && track.is_some()) {
            let clipper = self.clipper.as_deref();
            play_track(&self.container, clipper, track, resources.scale, corner);
            stats.add(0);
        }
        if let Some(clipper) = self
            .clipper
            .as_ref()
            .filter(|_| is_clipped || track_changed)
        {
            let insert = around_content(clipper, &self.container);
            self.corners.follow(layer, resources.scale, insert);
        }
        let may_turn = !self.has_turned && (is_moved || track_changed);
        let begins_to_turn = may_turn && is_turned(layer);
        self.has_turned |= begins_to_turn;
        let stretch = layer.stretch();
        PlaceChange {
            is_stretched: std::mem::replace(&mut self.stretch, stretch) != stretch,
            lift,
            begins_to_turn,
        }
    }

    pub(super) fn go_to(&mut self, place: &Placement, stats: &mut SyncStats) {
        let before = self.origin;
        self.move_to(place);
        slide::position_changed(&self.container, before, self.origin);
        stats.add(0);
    }

    // Returns `None` if there is no such way, and there was none before either.
    pub(super) fn follow_stretch<'a>(&mut self, layer: &'a Layer, scale: f32) -> Option<Along<'a>> {
        let along = stretch_along(layer, scale);
        let was_stretching = std::mem::replace(&mut self.is_stretching, along.is_some());
        (along.is_some() || was_stretching).then_some(along)
    }

    pub(super) fn outermost(&self) -> &CALayer {
        self.clipper.as_deref().unwrap_or(&self.container)
    }

    fn take_place(&self, old: &CALayer, new: &CALayer) {
        if self.level > 0 {
            new.setZPosition(self.level as f64);
            old.setZPosition(0.0);
        }
        if let Some(around) = old.superlayer() {
            // SAFETY: the old one is in this layer, and the new one in none.
            unsafe { around.replaceSublayer_with(old, new) };
        }
    }

    fn sync_clip(&mut self, layer: &Layer) -> f32 {
        let clip = layer.placement().clip;
        let before = self.clip_to(clip);
        let Some(clipper) = &self.clipper else {
            return 0.0;
        };
        slide::rect_changed(clipper, before, self.clip);
        let is_out = clip.is_some_and(|clip| clip.is_empty());
        clipper.setHidden(layer.track().is_none() && is_out);
        slide::lift_between(before, self.clip)
    }

    fn clip_to(&mut self, clip: Option<Clip>) -> Rect {
        if clip.is_none() && self.clipper.is_none() {
            return Rect::default();
        }
        if self.clipper.is_none() {
            self.clipper = Some(self.insert_clipper());
        }
        let now = clip.unwrap_or_default().rect;
        if let Some(clipper) = &self.clipper {
            clipper.setMasksToBounds(clip.is_some());
            set_rect(clipper, now);
        }
        std::mem::replace(&mut self.clip, now)
    }

    fn insert_clipper(&self) -> Retained<CALayer> {
        let clipper = new_node();
        let container = &self.container;
        self.take_place(container, &clipper);
        clipper.setOpacity(container.opacity());
        container.setOpacity(1.0);
        clipper.addSublayer(container);
        clipper
    }

    fn move_to(&mut self, place: &Placement) {
        self.origin = NodePlacement::new(place, [0.0, 0.0]).position;
        let to = NodePlacement::new(place, self.corner);
        let before = std::mem::replace(&mut self.placement, to);
        if to.position != before.position {
            self.container.setPosition(to_point(to.position));
        }
        if to.transform != before.transform {
            let transform = to_affine_transform(to.transform);
            self.container.setAffineTransform(transform);
        }
    }
}

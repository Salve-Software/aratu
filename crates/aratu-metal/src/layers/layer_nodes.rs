//! The nodes of one layer of the scene.

use std::time::Instant;

use aratu_render::SyncStats;
use aratu_scene::{ImageStyle, Images, Layer, Placement, QuadStyle, Rect};
use objc2::rc::Retained;
use objc2_quartz_core::CALayer;

use super::images::ImageSurfaces;
use super::nodes::{Nodes, is_empty, new_node, set_rect};
use super::placement::{NodePlacement, play_track, to_affine_transform, to_point};
use super::sight::{Screen, holds};
use crate::boxes::{self, ColorCache};
use crate::pages::Pages;
use crate::runs::Runs;
use crate::slide;
use crate::tracks::Timing;

// In screens on each side of what is in sight: made at once, made in the frames that follow, and
// let go beyond it.
pub(super) const NEAR: f32 = 0.125;
pub(super) const AHEAD: [f32; 2] = [1.0, 4.0];
pub(super) const KEPT: f32 = 5.0;
// Above all the groups of boxes, and above those of pictures.
const PICTURES: f64 = 1e6;
const TEXT: f64 = 2e6;
const MAX_GROUPS_AHEAD: usize = 128;

pub(super) struct Resources<'a> {
    pub(super) root: &'a CALayer,
    pub(super) images: &'a Images,
    pub(super) surfaces: &'a mut ImageSurfaces,
    pub(super) colors: &'a mut ColorCache,
    pub(super) screen: Screen,
    pub(super) scale: f32,
}

pub(super) struct LayerNodes {
    clipper: Option<Retained<CALayer>>,
    clip: Rect,
    container: Retained<CALayer>,
    is_hung: bool,
    quads: Nodes<QuadStyle>,
    pictures: Nodes<ImageStyle>,
    pub(super) runs: Runs,
    opacity: f32,
    stretch: [f32; 2],
    is_stretching: bool,
    placement: NodePlacement,
    is_ahead_of: Option<Rect>,
}

impl LayerNodes {
    pub(super) fn new() -> Self {
        let container = new_node();
        Self {
            quads: Nodes::made_in_sight(&container, 0.0),
            pictures: Nodes::new(&container, PICTURES),
            runs: Runs::new(&container, TEXT),
            container,
            is_hung: false,
            clipper: None,
            clip: Rect::default(),
            opacity: 1.0,
            stretch: [0.0, 0.0],
            is_stretching: false,
            placement: NodePlacement::ORIGIN,
            is_ahead_of: None,
        }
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

    pub(super) fn leave(mut self, pages: &mut Pages) {
        self.runs.release_all(pages);
        self.outermost().removeFromSuperlayer();
    }

    pub(super) fn set_depth(&self, depth: usize) {
        self.outermost().setZPosition(depth as f64);
    }

    pub(super) fn reload_images(&self, images: &Images, surfaces: &mut ImageSurfaces) {
        self.pictures.reload(self.stretch, images, surfaces);
    }

    #[cfg(test)]
    pub(super) fn position(&self) -> [f32; 2] {
        self.placement.position
    }

    #[cfg(test)]
    pub(super) fn corner_radius(&self, slot: usize) -> f64 {
        self.quads.node(slot).cornerRadius()
    }

    #[cfg(test)]
    pub(super) fn places(&self) -> Vec<[f32; 2]> {
        let nodes = self.quads.iter();
        nodes.map(|(_, node)| [node.rect.x, node.rect.y]).collect()
    }

    #[cfg(test)]
    pub(super) fn groups_made(&self) -> usize {
        self.quads.groups_made()
    }

    pub(super) fn sync(
        &mut self,
        layer: &mut Layer,
        track_changed: bool,
        resources: &mut Resources<'_>,
        stats: &mut SyncStats,
    ) {
        layer.take_native_view_change();
        let moved = layer.take_offset_change();
        let clipped = layer.take_clip_change();
        let lift = if clipped {
            self.sync_clip(layer, resources.root)
        } else {
            0.0
        };
        self.quads.lift = lift;
        self.pictures.lift = lift;
        *self.runs.lift_mut() = lift;

        if moved && self.opacity != layer.opacity() {
            self.opacity = layer.opacity();
            self.outermost().setOpacity(self.opacity);
        }
        if moved || clipped {
            let to = NodePlacement::new(&layer.placement(), [0.0, 0.0]);
            let before = self.move_to(to);
            slide::position_changed(&self.container, before.position, to.position);
        }
        if moved {
            stats.add(0);
        }
        if track_changed {
            let clipper = self.clipper.as_deref();
            let track = layer.track();
            play_track(&self.container, clipper, track, resources.scale, [0.0; 2]);
            stats.add(0);
        }

        let stretch = layer.stretch();
        let resized = std::mem::replace(&mut self.stretch, stretch) != stretch;
        self.sync_quads(layer, resized, resources, stats);
        self.sync_pictures(layer, resized, resources, stats);
        if track_changed {
            self.animate_stretch(layer, resources);
        }
        self.quads.attach_new();
        self.pictures.attach_new();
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

    fn sync_quads(
        &mut self,
        layer: &mut Layer,
        resized: bool,
        resources: &mut Resources<'_>,
        stats: &mut SyncStats,
    ) {
        let (quads, stretch) = (&mut self.quads, self.stretch);
        quads.resize(layer.quads.slots());
        if resized {
            quads.place(0, layer.quads.rects(), stretch, stats);
        }
        (layer.quads).flush_rects(|first, rects| quads.place(first, rects, stretch, stats));
        layer.quads.flush_styles(|first, styles| {
            quads.set_styles(first, styles, resources.colors, stats);
        });
        if quads.has_all_made() {
            return;
        }
        let Some(sight) = resources.screen.part_of(layer, 0.0) else {
            return;
        };
        if quads.made_around.is_some_and(|made| holds(made, sight)) {
            return;
        }
        if let Some(near) = resources.screen.part_of(layer, NEAR) {
            let colors = &mut *resources.colors;
            quads.make_in(near, usize::MAX, &layer.quads, stretch, colors, stats);
            quads.made_around = Some(near);
            self.is_ahead_of = None;
        }
    }

    pub(super) fn make_ahead(
        &mut self,
        layer: &Layer,
        resources: &mut Resources<'_>,
        groups_left: &mut usize,
        stats: &mut SyncStats,
    ) -> bool {
        let screen = &resources.screen;
        let Some(sight) = screen.part_of(layer, 0.0) else {
            return true;
        };
        if self.is_ahead_of.is_some_and(|ahead| holds(ahead, sight)) {
            return true;
        }
        let areas = AHEAD.map(|screens| screen.part_of(layer, screens));
        for area in areas.into_iter().flatten() {
            let colors = &mut *resources.colors;
            let (quads, stretch) = (&layer.quads, self.stretch);
            let made = (self.quads).make_in(area, *groups_left, quads, stretch, colors, stats);
            self.quads.attach_new();
            *groups_left -= made;
            if self.quads.groups_made() >= MAX_GROUPS_AHEAD {
                break;
            }
            if *groups_left == 0 && !self.quads.has_all_made() {
                return false;
            }
        }
        if let Some(kept) = screen.part_of(layer, KEPT) {
            (self.quads).drop_outside(kept, &layer.quads, self.stretch);
        }
        self.is_ahead_of = areas[0];
        true
    }

    fn sync_pictures(
        &mut self,
        layer: &mut Layer,
        resized: bool,
        resources: &mut Resources<'_>,
        stats: &mut SyncStats,
    ) {
        let (pictures, stretch) = (&mut self.pictures, self.stretch);
        let Resources {
            images, surfaces, ..
        } = resources;
        pictures.resize(layer.pictures.slots());
        if resized {
            pictures.place(0, layer.pictures.rects(), stretch, surfaces, stats);
        }
        layer.pictures.flush_rects(|first, rects| {
            pictures.place(first, rects, stretch, surfaces, stats);
        });
        layer.pictures.flush_styles(|first, styles| {
            pictures.set_styles(first, styles, stretch, (images, surfaces), stats);
        });
    }

    fn animate_stretch(&mut self, layer: &Layer, resources: &Resources<'_>) {
        let track = layer.track().filter(|track| {
            let stretches = |pair: &[Placement]| pair[0].stretch != pair[1].stretch;
            Instant::now() < track.end() && track.places().windows(2).any(stretches)
        });
        let was_stretching = std::mem::replace(&mut self.is_stretching, track.is_some());
        if track.is_none() && !was_stretching {
            return;
        }
        let along = track.map(|track| (track, Timing::of(track, resources.scale)));
        let resize = |node: &CALayer, style: &QuadStyle, _, sizes: &[Rect], timing| {
            boxes::animate_size(node, style, sizes, timing);
        };
        (self.quads).animate_stretch(layer.quads.rects(), along, resize);
        (self.pictures).animate_stretch(
            layer.pictures.rects(),
            along,
            |node, style, laid_out, sizes, timing| {
                boxes::animate_radius(node, style.corner_radius(), sizes, timing);
                (resources.surfaces).animate_cut(node, style, laid_out, sizes, timing);
            },
        );
    }
}

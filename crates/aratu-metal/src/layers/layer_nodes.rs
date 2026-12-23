//! The nodes of one layer of the scene.

use std::time::Instant;

use aratu_render::SyncStats;
use aratu_scene::{ImageStyle, Images, Layer, Placement, QuadStyle, Rect};
use objc2::rc::Retained;
use objc2_quartz_core::CALayer;

use super::images::ImageSurfaces;
use super::nodes::{Nodes, add_node, is_empty, set_rect, widened};
use super::placement::{NodePlacement, play_track, to_affine_transform, to_point};
use super::sight::sight_of;
use crate::boxes::{self, ColorCache};
use crate::runs::Runs;
use crate::slide;
use crate::tracks::Timing;

// In parts of what is in sight, on each side: made at once, and made in the frames that follow.
const NEAR: f32 = 0.125;
const AHEAD: [f32; 2] = [1.0, 4.0];

pub(super) struct Resources<'a> {
    pub(super) root: &'a CALayer,
    pub(super) images: &'a Images,
    pub(super) surfaces: &'a mut ImageSurfaces,
    pub(super) colors: &'a mut ColorCache,
    pub(super) screen: Rect,
    pub(super) scale: f32,
}

pub(super) struct LayerNodes {
    clipper: Option<Retained<CALayer>>,
    clip: Rect,
    container: Retained<CALayer>,
    quads: Nodes<QuadStyle>,
    pictures: Nodes<ImageStyle>,
    pub(super) runs: Runs,
    opacity: f32,
    stretch: [f32; 2],
    is_stretching: bool,
    placement: NodePlacement,
    is_misplaced: bool,
    track_changed: bool,
    is_ahead_of: Option<Rect>,
}

impl LayerNodes {
    pub(super) fn new(root: &CALayer) -> Self {
        let container = add_node(root);
        Self {
            quads: Nodes::made_in_sight(&container),
            pictures: Nodes::new(&container),
            runs: Runs::new(&container),
            container,
            clipper: None,
            clip: Rect::default(),
            opacity: 1.0,
            stretch: [0.0, 0.0],
            is_stretching: false,
            placement: NodePlacement::ORIGIN,
            is_misplaced: false,
            track_changed: false,
            is_ahead_of: None,
        }
    }

    pub(super) fn set_depth(&self, depth: usize) {
        self.outermost().setZPosition(depth as f64);
    }

    pub(super) fn track_changed(&self) -> bool {
        self.track_changed
    }

    pub(super) fn reload_images(&self, images: &Images, surfaces: &mut ImageSurfaces) {
        self.pictures.reload(images, surfaces);
    }

    #[cfg(test)]
    pub(super) fn position(&self) -> [f32; 2] {
        self.placement.position
    }

    #[cfg(test)]
    pub(super) fn groups_made(&self) -> usize {
        self.quads.groups_made()
    }

    pub(super) fn sync(
        &mut self,
        layer: &mut Layer,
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
        self.sync_placement(layer, moved || clipped);
        if moved && !is_bare(layer) {
            stats.add(0);
        }
        self.track_changed = layer.take_track_change();
        if self.track_changed {
            let clipper = self.clipper.as_deref();
            let track = layer.track();
            play_track(&self.container, clipper, track, resources.scale, [0.0; 2]);
            stats.add(0);
        }

        let stretch = layer.stretch();
        let resized = std::mem::replace(&mut self.stretch, stretch) != stretch;
        self.sync_quads(layer, resized, resources, stats);
        self.sync_pictures(layer, resized, resources, stats);
        if self.track_changed {
            self.animate_stretch(layer, resources.scale);
        }
        self.quads.attach_new();
        self.pictures.attach_new();
    }

    fn outermost(&self) -> &CALayer {
        self.clipper.as_deref().unwrap_or(&self.container)
    }

    fn sync_clip(&mut self, layer: &Layer, root: &CALayer) -> f32 {
        if layer.clip().is_none() && self.clipper.is_none() {
            return 0.0;
        }
        let container = &self.container;
        let clipper = self
            .clipper
            .get_or_insert_with(|| insert_clipper(root, container));
        clipper.setMasksToBounds(layer.clip().is_some());
        let clip = layer.clip().unwrap_or_default();
        set_rect(clipper, clip);
        let before = std::mem::replace(&mut self.clip, clip);
        slide::rect_changed(clipper, before, clip);
        clipper.setHidden(layer.track().is_none() && layer.clip().is_some_and(is_empty));
        slide::lift_between(before, clip)
    }

    fn sync_placement(&mut self, layer: &Layer, changed: bool) {
        let was_misplaced = std::mem::take(&mut self.is_misplaced);
        if !changed && !was_misplaced {
            return;
        }
        if is_bare(layer) {
            self.is_misplaced = true;
            return;
        }
        let placement = NodePlacement::new(&layer.placement(), [0.0, 0.0]);
        let before = std::mem::replace(&mut self.placement, placement);
        if placement.position != before.position {
            self.container.setPosition(to_point(placement.position));
            if !was_misplaced {
                slide::position_changed(&self.container, before.position, placement.position);
            }
        }
        if placement.transform != before.transform {
            let transform = to_affine_transform(placement.transform);
            self.container.setAffineTransform(transform);
        }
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
        if let Some(sight) = sight_of(layer, resources.screen)
            && !quads.made_around.is_some_and(|made| holds(made, sight))
        {
            let near = widened(sight, [NEAR * sight.w, NEAR * sight.h]);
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
        if self.quads.has_all_made() {
            return true;
        }
        let Some(sight) = sight_of(layer, resources.screen) else {
            return true;
        };
        if self.is_ahead_of.is_some_and(|ahead| holds(ahead, sight)) {
            return true;
        }
        for screens in AHEAD {
            let area = widened(sight, [screens * sight.w, screens * sight.h]);
            let colors = &mut *resources.colors;
            let made = (self.quads).make_in(
                area,
                *groups_left,
                &layer.quads,
                self.stretch,
                colors,
                stats,
            );
            self.quads.attach_new();
            *groups_left -= made;
            if *groups_left == 0 {
                return false;
            }
        }
        self.is_ahead_of = Some(widened(sight, [sight.w, sight.h]));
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
        pictures.resize(layer.pictures.slots());
        if resized {
            pictures.place(0, layer.pictures.rects(), stretch, stats);
        }
        (layer.pictures).flush_rects(|first, rects| pictures.place(first, rects, stretch, stats));
        let Resources {
            images, surfaces, ..
        } = resources;
        layer.pictures.flush_styles(|first, styles| {
            pictures.set_styles(first, styles, images, surfaces, stats);
        });
    }

    fn animate_stretch(&mut self, layer: &Layer, scale: f32) {
        let track = layer.track().filter(|track| {
            let stretches = |pair: &[Placement]| pair[0].stretch != pair[1].stretch;
            Instant::now() < track.end() && track.places().windows(2).any(stretches)
        });
        let was_stretching = std::mem::replace(&mut self.is_stretching, track.is_some());
        if track.is_none() && !was_stretching {
            return;
        }
        let along = track.map(|track| (track, Timing::of(track, scale)));
        (self.quads).animate_stretch(layer.quads.rects(), along, boxes::animate_size);
        (self.pictures).animate_stretch(
            layer.pictures.rects(),
            along,
            |node, style, sizes, timing| {
                boxes::animate_radius(node, style.corner_radius(), sizes, timing);
            },
        );
    }
}

fn holds(outer: Rect, inner: Rect) -> bool {
    outer.union(inner) == outer
}

fn is_bare(layer: &Layer) -> bool {
    layer.quads.is_empty() && layer.pictures.is_empty() && layer.glyphs.is_empty()
}

fn insert_clipper(root: &CALayer, container: &CALayer) -> Retained<CALayer> {
    let clipper = add_node(root);
    clipper.setZPosition(container.zPosition());
    clipper.setOpacity(container.opacity());
    container.setZPosition(0.0);
    container.setOpacity(1.0);
    clipper.addSublayer(container);
    clipper
}

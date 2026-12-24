//! The nodes of one layer of the scene.

use aratu_render::SyncStats;
use aratu_scene::{ImageStyle, Images, Layer, Placement, QuadStyle, Rect};
use objc2_quartz_core::CALayer;

use super::holder::{Holder, PlaceChange};
use super::images::ImageSurfaces;
use super::nodes::{Nodes, new_node};
use super::sight::{Screen, holds};
use crate::boxes::{self, ColorCache};
use crate::pages::Pages;
use crate::runs::Runs;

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
    holder: Holder,
    quads: Nodes<QuadStyle>,
    pictures: Nodes<ImageStyle>,
    pub(super) runs: Runs,
    is_ahead_of: Option<Rect>,
}

impl LayerNodes {
    pub(super) fn new() -> Self {
        let container = new_node();
        Self {
            quads: Nodes::made_in_sight(&container, 0.0),
            pictures: Nodes::new(&container, PICTURES),
            runs: Runs::new(&container, TEXT),
            holder: Holder::new(container),
            is_ahead_of: None,
        }
    }

    pub(super) fn put(&mut self, place: &Placement, root: &CALayer) {
        self.holder.put(place, root);
    }

    pub(super) fn hang(&mut self, root: &CALayer, depth: usize) {
        self.holder.hang(root, depth);
    }

    pub(super) fn leave(mut self, pages: &mut Pages) {
        self.runs.release_all(pages);
        self.holder.leave();
    }

    pub(super) fn set_depth(&self, depth: usize) {
        self.holder.set_depth(depth);
    }

    pub(super) fn reload_images(&self, images: &Images, surfaces: &mut ImageSurfaces) {
        self.pictures
            .reload(self.holder.stretch(), images, surfaces);
    }

    #[cfg(test)]
    pub(super) fn position(&self) -> [f32; 2] {
        self.holder.position()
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
        let PlaceChange {
            is_moved,
            is_stretched,
            lift,
        } = self.holder.sync(layer, resources.root);
        self.quads.lift = lift;
        self.pictures.lift = lift;
        *self.runs.lift_mut() = lift;
        if is_moved {
            stats.add(0);
        }
        if track_changed {
            self.holder.play(layer.track(), resources.scale);
            stats.add(0);
        }

        self.sync_quads(layer, is_stretched, resources, stats);
        self.sync_pictures(layer, is_stretched, resources, stats);
        if track_changed {
            self.animate_stretch(layer, resources);
        }
        self.quads.attach_new();
        self.pictures.attach_new();
    }

    fn sync_quads(
        &mut self,
        layer: &mut Layer,
        is_stretched: bool,
        resources: &mut Resources<'_>,
        stats: &mut SyncStats,
    ) {
        let (quads, stretch) = (&mut self.quads, self.holder.stretch());
        quads.resize(layer.quads.slots());
        if is_stretched {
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
            let (quads, stretch) = (&layer.quads, self.holder.stretch());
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
            (self.quads).drop_outside(kept, &layer.quads, self.holder.stretch());
        }
        self.is_ahead_of = areas[0];
        true
    }

    fn sync_pictures(
        &mut self,
        layer: &mut Layer,
        is_stretched: bool,
        resources: &mut Resources<'_>,
        stats: &mut SyncStats,
    ) {
        let (pictures, stretch) = (&mut self.pictures, self.holder.stretch());
        let Resources {
            images, surfaces, ..
        } = resources;
        pictures.resize(layer.pictures.slots());
        if is_stretched {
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
        let Some(along) = self.holder.follow_stretch(layer, resources.scale) else {
            return;
        };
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

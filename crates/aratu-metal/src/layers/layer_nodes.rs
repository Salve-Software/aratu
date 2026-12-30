//! The nodes of one layer of the scene.

use aratu_render::SyncStats;
use aratu_scene::{Atlas, ImageStyle, Images, Layer, QuadStyle, Ramps, Rect};
use objc2::rc::Retained;
use objc2_quartz_core::CALayer;

use super::holder::{Along, PlaceChange, stretch_along};
use super::images::ImageSurfaces;
use super::nodes::{Node, Nodes};
use super::sight::{EVERYWHERE, Screen, holds};
use crate::boxes::{self, ColorCache, Paints};
use crate::pages::{NewText, Pages};
use crate::rounding;
use crate::runs::Runs;
use crate::shapes::Shapes;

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
    pub(super) images: &'a Images,
    pub(super) ramps: &'a Ramps,
    pub(super) surfaces: &'a mut ImageSurfaces,
    pub(super) colors: &'a mut ColorCache,
    pub(super) screen: Screen,
    pub(super) scale: f32,
}

impl Resources<'_> {
    pub(super) fn paints(&mut self) -> Paints<'_> {
        Paints {
            colors: self.colors,
            ramps: self.ramps,
            images: (self.images, self.surfaces),
            scale: self.scale,
        }
    }
}

pub(super) struct LayerNodes {
    quads: Nodes<QuadStyle>,
    pictures: Nodes<ImageStyle>,
    hides_pictures: bool,
    shapes: Shapes,
    pub(super) runs: Runs,
    is_ahead_of: Option<Rect>,
    is_stretching: bool,
    awaits_new_runs: bool,
}

impl LayerNodes {
    pub(super) fn new(container: &Retained<CALayer>) -> Self {
        Self {
            quads: Nodes::made_in_sight(container, 0.0),
            pictures: Nodes::new(container, PICTURES),
            hides_pictures: false,
            shapes: Shapes::default(),
            runs: Runs::new(container, TEXT),
            is_ahead_of: None,
            is_stretching: false,
            awaits_new_runs: false,
        }
    }

    pub(super) fn adopt(&mut self, first: Node<QuadStyle>, has_turned: bool) {
        self.quads.adopt(first);
        if has_turned {
            self.quads.smooth_edges();
        }
    }

    pub(super) fn reload_images(
        &self,
        stretch: [f32; 2],
        images: &Images,
        surfaces: &mut ImageSurfaces,
    ) {
        self.pictures.reload(stretch, images, surfaces);
    }

    #[cfg(test)]
    pub(super) fn box_at(&self, slot: usize) -> Option<&Node<QuadStyle>> {
        self.quads.get(slot)
    }

    // Where nothing is to be made, which is everywhere if there is nothing more.
    pub(super) fn made_part(&self) -> Option<Rect> {
        if !self.quads.has_all_made() {
            return self.is_ahead_of.and(self.quads.made_around);
        }
        let is_loose = self.quads.is_loose();
        is_loose.then_some(EVERYWHERE).or(self.is_ahead_of)
    }

    #[cfg(test)]
    pub(super) fn picture_at(&self, slot: usize) -> Option<&Node<ImageStyle>> {
        self.pictures.get(slot)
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
        &PlaceChange {
            is_stretched,
            lift,
            begins_to_turn,
        }: &PlaceChange,
        has_new_content: bool,
        resources: &mut Resources<'_>,
        stats: &mut SyncStats,
    ) {
        if begins_to_turn {
            self.quads.smooth_edges();
        }
        self.quads.lift = lift;
        self.pictures.lift = lift;
        *self.runs.lift_mut() = lift;
        let slots = [layer.quads.slots(), layer.pictures.slots()];
        let has_others = [self.quads.len(), self.pictures.len()] != slots;
        if has_new_content || is_stretched || has_others {
            self.sync_quads(layer, is_stretched, resources, stats);
            self.sync_pictures(layer, is_stretched, resources, stats);
            self.pictures.attach_new();
        }
        self.make_what_is_near(layer, resources, stats);
        self.quads.attach_new();
        self.show_pictures_or_shapes();
    }

    fn sync_quads(
        &mut self,
        layer: &mut Layer,
        is_stretched: bool,
        resources: &mut Resources<'_>,
        stats: &mut SyncStats,
    ) {
        let (quads, stretch) = (&mut self.quads, layer.stretch());
        quads.resize(layer.quads.slots());
        let mut paints = resources.paints();
        if is_stretched {
            quads.place(0, layer.quads.rects(), stretch, &mut paints, stats);
        }
        layer.quads.flush_rects(|first, rects| {
            quads.place(first, rects, stretch, &mut paints, stats);
        });
        layer.quads.flush_styles(|first, styles| {
            quads.set_styles(first, styles, &mut paints, stats);
        });
    }

    fn make_what_is_near(
        &mut self,
        layer: &Layer,
        resources: &mut Resources<'_>,
        stats: &mut SyncStats,
    ) {
        let (quads, stretch) = (&mut self.quads, layer.stretch());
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
            let paints = &mut resources.paints();
            quads.make_in(near, usize::MAX, &layer.quads, stretch, paints, stats);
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
        if self.quads.len() == 0 {
            return true;
        }
        let screen = &resources.screen;
        let Some(sight) = screen.part_of(layer, 0.0) else {
            return true;
        };
        if self.is_ahead_of.is_some_and(|ahead| holds(ahead, sight)) {
            return true;
        }
        let areas = AHEAD.map(|screens| screen.part_of(layer, screens));
        for area in areas.into_iter().flatten() {
            let paints = &mut Paints {
                colors: resources.colors,
                ramps: resources.ramps,
                images: (resources.images, resources.surfaces),
                scale: resources.scale,
            };
            let (quads, stretch) = (&layer.quads, layer.stretch());
            let made = (self.quads).make_in(area, *groups_left, quads, stretch, paints, stats);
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
            (self.quads).drop_outside(kept, &layer.quads, layer.stretch());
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
        let (pictures, stretch) = (&mut self.pictures, layer.stretch());
        let Resources {
            images,
            surfaces,
            scale,
            ..
        } = resources;
        pictures.resize(layer.pictures.slots());
        if is_stretched {
            pictures.place(
                0,
                layer.pictures.rects(),
                stretch,
                (surfaces, *scale),
                stats,
            );
        }
        layer.pictures.flush_rects(|first, rects| {
            pictures.place(first, rects, stretch, (surfaces, *scale), stats);
        });
        layer.pictures.flush_styles(|first, styles| {
            pictures.set_styles(first, styles, stretch, (images, surfaces, *scale), stats);
        });
    }

    pub(super) fn follow_shapes(
        &mut self,
        layer: &Layer,
        has_changed: bool,
        resources: &mut Resources<'_>,
    ) {
        if has_changed || self.shapes.are_shown() && layer.shapes().is_none() {
            let place = (&*self.pictures.container, PICTURES);
            (self.shapes).follow(layer, place, resources.colors, resources.scale);
            self.show_pictures_or_shapes();
        }
    }

    fn show_pictures_or_shapes(&mut self) {
        let has_shapes = self.shapes.are_shown();
        if has_shapes || self.hides_pictures {
            let opacity = if has_shapes { 0.0 } else { 1.0 };
            let pictures = self.pictures.iter();
            pictures.for_each(|(_, picture)| picture.layer.setOpacity(opacity));
            self.hides_pictures = has_shapes;
        }
    }

    pub(super) fn show_runs(
        &mut self,
        layer: &Layer,
        from: (&Atlas, f32),
        pages: &mut Pages,
        new: &mut NewText,
        stats: &mut SyncStats,
    ) {
        let has_new = self.runs.show(&layer.glyphs, from, pages, new, stats);
        let was_awaiting = std::mem::take(&mut self.awaits_new_runs);
        if was_awaiting || has_new && self.is_stretching {
            let along = stretch_along(layer, from.1);
            self.runs.animate_stretch(&layer.glyphs, along);
        }
    }

    pub(super) fn animate_stretch(
        &mut self,
        layer: &Layer,
        along: Along<'_>,
        surfaces: &ImageSurfaces,
    ) {
        (self.is_stretching, self.awaits_new_runs) = (along.is_some(), true);
        (self.quads).animate_stretch(layer.quads.rects(), along, boxes::animate_size);
        (self.pictures).animate_stretch(
            layer.pictures.rects(),
            along,
            |node, style, laid_out, sizes, timing| {
                rounding::animate_corners(node, style.radii(), sizes, timing);
                surfaces.animate_cut(node, style, laid_out, sizes, timing);
            },
        );
    }
}

//! The nodes that show boxes and pictures.

use aratu_render::SyncStats;
use aratu_scene::{ImageStyle, Images, QuadStyle, Rect, Store};
use objc2_quartz_core::{CAEdgeAntialiasingMask, CALayer};

use super::images::ImageSurfaces;
use super::nodes::{Node, Nodes, ORIGIN, is_empty, set_rect, stretched};
use super::sight::{overlap, widened};
use crate::boxes::gradients::{gradient_layer, is_gradient};
use crate::boxes::{self, Paints};
use crate::rounding::{self, Rounding};

impl Nodes<QuadStyle> {
    pub(super) fn make_in(
        &mut self,
        area: Rect,
        most: usize,
        quads: &Store<QuadStyle>,
        stretch: [f32; 2],
        paints: &mut Paints<'_>,
        stats: &mut SyncStats,
    ) -> usize {
        let mut made = 0;
        for group in 0..self.group_count() {
            if self.is_made(group) || !self.is_in(area, group, quads, stretch) {
                continue;
            }
            if made == most {
                break;
            }
            made += 1;
            self.make_group(group);
            let slots = self.slots_of(group);
            let slots = slots.start..slots.end.min(quads.slots());
            let rects = &quads.rects()[slots.clone()];
            self.place(slots.start, rects, stretch, paints, stats);
            self.set_styles(slots.start, &quads.styles()[slots], paints, stats);
        }
        made
    }

    pub(super) fn drop_outside(&mut self, area: Rect, quads: &Store<QuadStyle>, stretch: [f32; 2]) {
        for group in 0..self.group_count() {
            if self.is_made(group) && !self.is_in(area, group, quads, stretch) {
                self.drop_group(group);
            }
        }
    }

    fn is_in(&self, area: Rect, group: usize, quads: &Store<QuadStyle>, stretch: [f32; 2]) -> bool {
        let slots = self.slots_of(group);
        let slots = slots.start..slots.end.min(quads.slots());
        if slots.is_empty() {
            return false;
        }
        let rects = &quads.rects()[slots.clone()];
        let mut boxes = rects.iter().zip(&quads.styles()[slots]);
        boxes.any(|(rect, style)| {
            let around = widened(stretched(*rect, stretch), [style.shadow_margin(); 2]);
            !is_empty(*rect) && overlap(around, area)
        })
    }

    pub(super) fn place(
        &mut self,
        first: usize,
        rects: &[Rect],
        stretch: [f32; 2],
        paints: &mut Paints<'_>,
        stats: &mut SyncStats,
    ) {
        let lift = self.lift;
        for (slot, rect) in (first..).zip(rects) {
            let Some(node) = self.get_mut(slot) else {
                self.made_around = None;
                continue;
            };
            let before = node.rect;
            node.set_rect(stretched(*rect, stretch), lift, stats);
            node.follow_size(before, paints);
        }
    }

    pub(super) fn set_styles(
        &mut self,
        first: usize,
        styles: &[QuadStyle],
        paints: &mut Paints<'_>,
        stats: &mut SyncStats,
    ) {
        for (slot, style) in (first..).zip(styles) {
            if let Some(node) = self.get_mut(slot) {
                node.set_style(style, paints, stats);
            }
        }
    }
}

impl Node<QuadStyle> {
    pub(super) fn set_size(
        &mut self,
        rect: Rect,
        lift: f32,
        paints: &mut Paints<'_>,
        stats: &mut SyncStats,
    ) {
        let before = self.rect;
        self.show_without_moving(rect, lift, stats);
        self.follow_size(before, paints);
    }

    fn follow_size(&self, before: Rect, paints: &mut Paints<'_>) {
        if let Some(style) = &self.content
            && [before.w, before.h] != [self.rect.w, self.rect.h]
            && !boxes::follows_its_bounds(style)
        {
            boxes::show(
                &self.layer,
                Some((*style, before)),
                (style, self.rect),
                paints,
            );
        }
    }

    pub(super) fn set_style(
        &mut self,
        style: &QuadStyle,
        paints: &mut Paints<'_>,
        stats: &mut SyncStats,
    ) {
        let mut before = self.content;
        if before == Some(*style) {
            return;
        }
        if is_gradient(style) && !before.as_ref().is_some_and(is_gradient) {
            self.become_gradient();
            before = None;
        }
        let before = before.map(|before| (before, self.rect));
        boxes::show(&self.layer, before, (style, self.rect), paints);
        self.content = Some(*style);
        stats.add(0);
    }

    fn become_gradient(&mut self) {
        let gradient = gradient_layer();
        gradient.setAnchorPoint(ORIGIN);
        set_rect(&gradient, self.rect);
        gradient.setHidden(self.is_hidden);
        gradient.setAllowsEdgeAntialiasing(self.layer.allowsEdgeAntialiasing());
        let old = std::mem::replace(&mut self.layer, gradient);
        if let Some(group) = old.superlayer() {
            // SAFETY: the old node is in this layer, and the new one in none.
            unsafe { group.replaceSublayer_with(&old, &self.layer) };
        }
    }
}

// A smooth edge of each of two pictures side by side is a line between them. UIKit has none by itself.
fn end_sharply(picture: &CALayer) {
    if cfg!(target_os = "macos") {
        picture.setEdgeAntialiasingMask(CAEdgeAntialiasingMask::empty());
    }
}

impl Nodes<ImageStyle> {
    pub(super) fn place(
        &mut self,
        first: usize,
        rects: &[Rect],
        stretch: [f32; 2],
        (surfaces, scale): (&ImageSurfaces, f32),
        stats: &mut SyncStats,
    ) {
        let lift = self.lift;
        for (slot, rect) in (first..).zip(rects) {
            let Some(node) = self.get_mut(slot) else {
                continue;
            };
            let before = node.rect;
            node.set_rect(stretched(*rect, stretch), lift, stats);
            if let Some(style) = node.content
                && [before.w, before.h] != [node.rect.w, node.rect.h]
            {
                let [was, is] = [before, node.rect].map(|of| Rounding::new(style.radii(), of));
                rounding::cut_corners(&node.layer, was, is, node.rect, scale);
                surfaces.cut(&node.layer, &style, node.rect, stretch);
            }
        }
    }

    pub(super) fn set_styles(
        &mut self,
        first: usize,
        styles: &[ImageStyle],
        stretch: [f32; 2],
        (images, surfaces, scale): (&Images, &mut ImageSurfaces, f32),
        stats: &mut SyncStats,
    ) {
        for (slot, style) in (first..).zip(styles) {
            let Some(node) = self.get_mut(slot) else {
                continue;
            };
            if node.content == Some(*style) && ImageSurfaces::is_any_on(&node.layer) {
                continue;
            }
            if node.content.is_none() {
                end_sharply(&node.layer);
            }
            surfaces.show(&node.layer, style.image(), images);
            surfaces.cut(&node.layer, style, node.rect, stretch);
            let [was, is] = [node.content.unwrap_or_default(), *style]
                .map(|style| Rounding::new(style.radii(), node.rect));
            rounding::cut_corners(&node.layer, was, is, node.rect, scale);
            node.content = Some(*style);
            stats.add(0);
        }
    }

    pub(super) fn reload(&self, stretch: [f32; 2], images: &Images, surfaces: &mut ImageSurfaces) {
        for (_, node) in self.iter() {
            if let Some(style) = &node.content {
                surfaces.show(&node.layer, style.image(), images);
                surfaces.cut(&node.layer, style, node.rect, stretch);
            }
        }
    }
}

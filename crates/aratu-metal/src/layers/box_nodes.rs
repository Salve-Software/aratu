//! The nodes that show boxes and pictures.

use aratu_render::SyncStats;
use aratu_scene::{ImageStyle, Images, QuadKind, QuadStyle, Rect, Store};

use super::images::ImageSurfaces;
use super::nodes::{Node, Nodes, ORIGIN, is_empty, set_rect, stretched};
use super::sight::{overlap, widened};
use crate::boxes::{self, ColorCache, Rounding};

pub(super) fn is_gradient(style: &QuadStyle) -> bool {
    matches!(style.kind(), QuadKind::Gradient { .. })
}

impl Nodes<QuadStyle> {
    pub(super) fn make_in(
        &mut self,
        area: Rect,
        most: usize,
        quads: &Store<QuadStyle>,
        stretch: [f32; 2],
        colors: &mut ColorCache,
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
            self.place(slots.start, &quads.rects()[slots.clone()], stretch, stats);
            self.set_styles(slots.start, &quads.styles()[slots], colors, stats);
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
            node.follow_size(before);
        }
    }

    pub(super) fn set_styles(
        &mut self,
        first: usize,
        styles: &[QuadStyle],
        colors: &mut ColorCache,
        stats: &mut SyncStats,
    ) {
        for (slot, style) in (first..).zip(styles) {
            if let Some(node) = self.get_mut(slot) {
                node.set_style(style, colors, stats);
            }
        }
    }
}

impl Node<QuadStyle> {
    pub(super) fn set_size(&mut self, rect: Rect, lift: f32, stats: &mut SyncStats) {
        let before = self.rect;
        self.show_without_moving(rect, lift, stats);
        self.follow_size(before);
    }

    fn follow_size(&self, before: Rect) {
        if let Some(style) = &self.content
            && [before.w, before.h] != [self.rect.w, self.rect.h]
        {
            boxes::update_size(&self.layer, style, before, self.rect);
        }
    }

    pub(super) fn set_style(
        &mut self,
        style: &QuadStyle,
        colors: &mut ColorCache,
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
        boxes::apply_style(&self.layer, before, style, self.rect, colors);
        self.content = Some(*style);
        stats.add(0);
    }

    fn become_gradient(&mut self) {
        let gradient = boxes::gradient_layer();
        gradient.setAnchorPoint(ORIGIN);
        set_rect(&gradient, self.rect);
        gradient.setHidden(self.is_hidden);
        let old = std::mem::replace(&mut self.layer, gradient);
        if let Some(group) = old.superlayer() {
            // SAFETY: the old node is in this layer, and the new one in none.
            unsafe { group.replaceSublayer_with(&old, &self.layer) };
        }
    }
}

impl Nodes<ImageStyle> {
    pub(super) fn place(
        &mut self,
        first: usize,
        rects: &[Rect],
        stretch: [f32; 2],
        surfaces: &ImageSurfaces,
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
                boxes::update_radius(&node.layer, style.corner_radius(), before, node.rect);
                surfaces.cut(&node.layer, &style, node.rect, stretch);
            }
        }
    }

    pub(super) fn set_styles(
        &mut self,
        first: usize,
        styles: &[ImageStyle],
        stretch: [f32; 2],
        (images, surfaces): (&Images, &mut ImageSurfaces),
        stats: &mut SyncStats,
    ) {
        for (slot, style) in (first..).zip(styles) {
            let Some(node) = self.get_mut(slot) else {
                continue;
            };
            if node.content == Some(*style) {
                continue;
            }
            surfaces.show(&node.layer, style, images);
            surfaces.cut(&node.layer, style, node.rect, stretch);
            let [before, now] = [node.content.unwrap_or_default(), *style].map(|style| Rounding {
                radius: style.corner_radius(),
                corners: style.rounded(),
                of: node.rect,
            });
            boxes::set_rounding(&node.layer, before, now);
            node.layer.setMasksToBounds(style.corner_radius() > 0.0);
            node.content = Some(*style);
            stats.add(0);
        }
    }

    pub(super) fn reload(&self, stretch: [f32; 2], images: &Images, surfaces: &mut ImageSurfaces) {
        for (_, node) in self.iter() {
            if let Some(style) = &node.content {
                surfaces.show(&node.layer, style, images);
                surfaces.cut(&node.layer, style, node.rect, stretch);
            }
        }
    }
}

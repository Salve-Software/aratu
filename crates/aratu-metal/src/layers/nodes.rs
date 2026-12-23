//! The `CALayer`s that show a scene, called nodes to tell them from the layers of the scene.

use std::ops::Range;

use aratu_render::SyncStats;
use aratu_scene::{ImageStyle, Images, QuadKind, QuadStyle, Rect, Store, Track};
use objc2::rc::Retained;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_quartz_core::CALayer;

use super::images::ImageSurfaces;
use crate::boxes::{self, ColorCache, Rounding};
use crate::slide;
use crate::tracks::{self, Timing};

pub(super) const ORIGIN: CGPoint = CGPoint { x: 0.0, y: 0.0 };
const NODES_PER_GROUP: usize = 16;

fn new_node() -> Retained<CALayer> {
    let node = CALayer::new();
    node.setAnchorPoint(ORIGIN);
    node
}

fn new_hidden_node() -> Retained<CALayer> {
    let node = new_node();
    node.setHidden(true);
    node
}

pub(super) fn add_node(parent: &CALayer) -> Retained<CALayer> {
    let node = new_node();
    parent.addSublayer(&node);
    node
}

pub(super) fn set_rect(node: &CALayer, rect: Rect) {
    node.setHidden(is_empty(rect));
    set_position(node, rect);
    node.setBounds(bounds_of(rect));
}

pub(super) fn bounds_of(rect: Rect) -> CGRect {
    CGRect {
        origin: ORIGIN,
        size: CGSize {
            width: f64::from(rect.w),
            height: f64::from(rect.h),
        },
    }
}

pub(super) fn is_empty(rect: Rect) -> bool {
    rect.w <= 0.0 || rect.h <= 0.0
}

fn set_position(node: &CALayer, rect: Rect) {
    node.setPosition(CGPoint {
        x: f64::from(rect.x),
        y: f64::from(rect.y),
    });
}

fn stretched(rect: Rect, [wider, taller]: [f32; 2]) -> Rect {
    if rect.w <= 0.0 && rect.h <= 0.0 {
        return rect;
    }
    Rect {
        w: (rect.w + wider).max(0.0),
        h: (rect.h + taller).max(0.0),
        ..rect
    }
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

pub(super) fn widened(rect: Rect, [aside, up]: [f32; 2]) -> Rect {
    Rect::new(
        rect.x - aside,
        rect.y - up,
        rect.w + 2.0 * aside,
        rect.h + 2.0 * up,
    )
}

pub(crate) struct Nodes<S> {
    parent: Retained<CALayer>,
    group_size: usize,
    waits_for_sight: bool,
    groups: Vec<Option<Retained<CALayer>>>,
    unmade_groups: usize,
    nodes: Vec<Option<Retained<CALayer>>>,
    loose_groups: Vec<usize>,
    loose_nodes: Vec<usize>,
    shown: Vec<(Rect, Option<S>)>,
    pub(super) made_around: Option<Rect>,
    pub(crate) lift: f32,
}

impl<S: Copy + PartialEq> Nodes<S> {
    pub(super) fn new(container: &CALayer) -> Self {
        Self::with_group_size(container, NODES_PER_GROUP)
    }

    pub(super) fn made_in_sight(container: &CALayer) -> Self {
        Self {
            waits_for_sight: true,
            ..Self::new(container)
        }
    }

    pub(crate) fn ungrouped(container: &CALayer) -> Self {
        Self::with_group_size(container, usize::MAX)
    }

    fn with_group_size(container: &CALayer, group_size: usize) -> Self {
        Self {
            parent: add_node(container),
            group_size,
            waits_for_sight: false,
            groups: Vec::new(),
            unmade_groups: 0,
            nodes: Vec::new(),
            loose_groups: Vec::new(),
            loose_nodes: Vec::new(),
            shown: Vec::new(),
            made_around: None,
            lift: 0.0,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn node(&self, slot: usize) -> &CALayer {
        self.nodes[slot].as_deref().expect("a node made before")
    }

    pub(crate) fn content(&self, slot: usize) -> Option<S> {
        self.shown[slot].1
    }

    pub(crate) fn set_content(&mut self, slot: usize, content: Option<S>) {
        self.shown[slot].1 = content;
    }

    pub(crate) fn is_hidden(&self, slot: usize) -> bool {
        self.shown[slot].0 == Rect::default()
    }

    pub(crate) fn clear(&mut self, slot: usize) {
        // SAFETY: clearing the contents is always allowed.
        unsafe { self.node(slot).setContents(None) };
    }

    pub(crate) fn set_rect(&mut self, slot: usize, rect: Rect, stats: &mut SyncStats) {
        let before = self.shown[slot].0;
        if before == rect {
            return;
        }
        let node = self.node(slot);
        if is_empty(rect) {
            node.setHidden(true);
        } else if before.w == rect.w && before.h == rect.h {
            set_position(node, rect);
        } else {
            set_rect(node, rect);
        }
        if is_empty(before) {
            slide::node_appeared(node, self.lift);
        } else {
            slide::rect_changed(node, before, rect);
        }
        self.shown[slot].0 = rect;
        stats.add(0);
    }

    pub(crate) fn resize(&mut self, slots: usize) {
        for slot in slots..self.nodes.len() {
            if self.shown[slot].0 != Rect::default() {
                self.node(slot).setHidden(true);
                self.shown[slot].0 = Rect::default();
            }
        }
        while self.nodes.len() < slots {
            let group = self.nodes.len() / self.group_size;
            if group == self.groups.len() {
                self.groups.push(None);
                self.unmade_groups += 1;
                if !self.waits_for_sight {
                    self.make_group(group);
                }
            }
            let is_made = self.groups[group].is_some();
            if is_made {
                self.loose_nodes.push(self.nodes.len());
            }
            self.nodes.push(is_made.then(new_hidden_node));
            self.shown.push((Rect::default(), None));
            self.made_around = None;
        }
    }

    // Core Animation takes note of each change of a layer that is on the screen, so new ones go
    // there when they are done.
    pub(crate) fn attach_new(&mut self) {
        for slot in self.loose_nodes.drain(..) {
            let group = self.groups[slot / self.group_size].as_deref();
            if let (Some(group), Some(node)) = (group, self.nodes[slot].as_deref()) {
                group.addSublayer(node);
            }
        }
        for group in self.loose_groups.drain(..) {
            if let Some(group) = self.groups[group].as_deref() {
                self.parent.addSublayer(group);
            }
        }
    }

    fn make_group(&mut self, at: usize) {
        let group = new_node();
        if self.waits_for_sight {
            group.setZPosition(at as f64);
        }
        for slot in self.slots_of(at) {
            let node = self.nodes[slot].insert(new_hidden_node());
            group.addSublayer(node);
        }
        self.groups[at] = Some(group);
        self.loose_groups.push(at);
        self.unmade_groups -= 1;
    }

    fn slots_of(&self, group: usize) -> Range<usize> {
        let first = group.saturating_mul(self.group_size);
        first..first.saturating_add(self.group_size).min(self.nodes.len())
    }

    pub(super) fn animate_stretch(
        &self,
        rects: &[Rect],
        along: Option<(&Track, Timing)>,
        animate_content: impl Fn(&CALayer, &S, &[Rect], Timing),
    ) {
        for (slot, node) in self.nodes.iter().enumerate() {
            let Some(node) = node else { continue };
            let (shown, content) = &self.shown[slot];
            let rect = rects.get(slot).copied().unwrap_or_default();
            let (Some((track, timing)), Some(content), true) =
                (along, content, rect.w.max(rect.h) > 0.0)
            else {
                tracks::stop(node);
                node.setHidden(is_empty(*shown));
                continue;
            };
            let places = track.places().iter();
            let sizes: Vec<Rect> = places.map(|place| stretched(rect, place.stretch)).collect();
            let bounds: Vec<CGRect> = sizes.iter().map(|size| bounds_of(*size)).collect();
            node.setHidden(false);
            tracks::play_bounds(node, &bounds, timing);
            animate_content(node, content, &sizes, timing);
        }
    }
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
        for group in 0..self.groups.len() {
            let slots = self.slots_of(group);
            let slots = slots.start..slots.end.min(quads.slots());
            if self.groups[group].is_some() || slots.is_empty() {
                continue;
            }
            let rects = &quads.rects()[slots.clone()];
            let styles = &quads.styles()[slots.clone()];
            let is_in_area = |(rect, style): (&Rect, &QuadStyle)| {
                let around = widened(stretched(*rect, stretch), [style.shadow_margin(); 2]);
                !is_empty(*rect) && overlap(around, area)
            };
            if !rects.iter().zip(styles).any(is_in_area) {
                continue;
            }
            if made == most {
                break;
            }
            made += 1;
            self.make_group(group);
            self.place(slots.start, rects, stretch, stats);
            self.set_styles(slots.start, styles, colors, stats);
        }
        made
    }

    #[cfg(test)]
    pub(super) fn groups_made(&self) -> usize {
        self.groups.len() - self.unmade_groups
    }

    pub(super) fn has_all_made(&self) -> bool {
        self.unmade_groups == 0
    }

    pub(super) fn place(
        &mut self,
        first: usize,
        rects: &[Rect],
        stretch: [f32; 2],
        stats: &mut SyncStats,
    ) {
        for (slot, rect) in (first..).zip(rects) {
            if self.nodes[slot].is_none() {
                self.made_around = None;
                continue;
            }
            let rect = stretched(*rect, stretch);
            let (before, style) = self.shown[slot];
            self.set_rect(slot, rect, stats);
            if let Some(style) = style
                && (before.w, before.h) != (rect.w, rect.h)
            {
                boxes::update_size(self.node(slot), &style, before, rect);
            }
        }
    }

    pub(super) fn set_styles(
        &mut self,
        first: usize,
        styles: &[QuadStyle],
        colors: &mut ColorCache,
        stats: &mut SyncStats,
    ) {
        let is_gradient = |style: &QuadStyle| matches!(style.kind(), QuadKind::Gradient { .. });
        for (slot, style) in (first..).zip(styles) {
            let (rect, mut before) = self.shown[slot];
            if before == Some(*style) || self.nodes[slot].is_none() {
                continue;
            }
            if is_gradient(style) && !before.as_ref().is_some_and(is_gradient) {
                self.replace_with_gradient(slot);
                before = None;
            }
            boxes::apply_style(self.node(slot), before, style, rect, colors);
            self.shown[slot].1 = Some(*style);
            stats.add(0);
        }
    }

    fn replace_with_gradient(&mut self, slot: usize) {
        let gradient = boxes::gradient_layer();
        gradient.setAnchorPoint(ORIGIN);
        set_rect(&gradient, self.shown[slot].0);
        let old = self.nodes[slot].replace(gradient);
        let group = old.as_ref().and_then(|old| old.superlayer());
        if let (Some(group), Some(old)) = (group, old) {
            // SAFETY: the old node is in this layer, and the new one in none.
            unsafe { group.replaceSublayer_with(&old, self.node(slot)) };
        }
    }
}

impl Nodes<ImageStyle> {
    pub(super) fn place(
        &mut self,
        first: usize,
        rects: &[Rect],
        stretch: [f32; 2],
        stats: &mut SyncStats,
    ) {
        for (slot, rect) in (first..).zip(rects) {
            let rect = stretched(*rect, stretch);
            let (before, style) = self.shown[slot];
            self.set_rect(slot, rect, stats);
            if let Some(style) = style {
                boxes::update_radius(self.node(slot), style.corner_radius(), before, rect);
            }
        }
    }

    pub(super) fn set_styles(
        &mut self,
        first: usize,
        styles: &[ImageStyle],
        images: &Images,
        surfaces: &mut ImageSurfaces,
        stats: &mut SyncStats,
    ) {
        for (slot, style) in (first..).zip(styles) {
            let (rect, before) = self.shown[slot];
            if before == Some(*style) {
                continue;
            }
            let node = self.node(slot);
            surfaces.show(node, style, images);
            let [before, now] = [before.unwrap_or_default(), *style].map(|style| Rounding {
                radius: style.corner_radius(),
                corners: style.rounded(),
                of: rect,
            });
            boxes::set_rounding(node, before, now);
            node.setMasksToBounds(style.corner_radius() > 0.0);
            self.shown[slot].1 = Some(*style);
            stats.add(0);
        }
    }

    pub(super) fn reload(&self, images: &Images, surfaces: &mut ImageSurfaces) {
        for (node, (_, style)) in self.nodes.iter().zip(&self.shown) {
            if let (Some(node), Some(style)) = (node, style) {
                surfaces.show(node, style, images);
            }
        }
    }
}

//! The `CALayer`s that show a scene, called nodes to tell them from the layers of the scene.

use aratu_render::SyncStats;
use aratu_scene::{ImageStyle, Images, QuadKind, QuadStyle, Rect, Track};
use objc2::rc::Retained;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_quartz_core::CALayer;

use super::images::ImageSurfaces;
use crate::boxes::{self, ColorCache};
use crate::slide;
use crate::tracks::{self, Timing};

pub(super) const ORIGIN: CGPoint = CGPoint { x: 0.0, y: 0.0 };
const NODES_PER_GROUP: usize = 16;

pub(super) fn add_node(parent: &CALayer) -> Retained<CALayer> {
    let node = CALayer::new();
    node.setAnchorPoint(ORIGIN);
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

pub(crate) struct Nodes<S> {
    parent: Retained<CALayer>,
    group_size: usize,
    groups: Vec<Retained<CALayer>>,
    nodes: Vec<Retained<CALayer>>,
    shown: Vec<(Rect, Option<S>)>,
    pub(crate) lift: f32,
}

impl<S: Copy + PartialEq> Nodes<S> {
    pub(super) fn new(container: &CALayer) -> Self {
        Self::with_group_size(container, NODES_PER_GROUP)
    }

    pub(crate) fn ungrouped(container: &CALayer) -> Self {
        Self::with_group_size(container, usize::MAX)
    }

    fn with_group_size(container: &CALayer, group_size: usize) -> Self {
        Self {
            parent: add_node(container),
            group_size,
            groups: Vec::new(),
            nodes: Vec::new(),
            shown: Vec::new(),
            lift: 0.0,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn node(&self, slot: usize) -> &CALayer {
        &self.nodes[slot]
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
        unsafe { self.nodes[slot].setContents(None) };
    }

    pub(crate) fn set_rect(&mut self, slot: usize, rect: Rect, stats: &mut SyncStats) {
        let before = self.shown[slot].0;
        if before == rect {
            return;
        }
        let node = &self.nodes[slot];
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
                self.nodes[slot].setHidden(true);
                self.shown[slot].0 = Rect::default();
            }
        }
        while self.nodes.len() < slots {
            let group = self.nodes.len() / self.group_size;
            if group == self.groups.len() {
                self.groups.push(add_node(&self.parent));
            }
            let node = add_node(&self.groups[group]);
            node.setHidden(true);
            self.nodes.push(node);
            self.shown.push((Rect::default(), None));
        }
    }

    pub(super) fn animate_stretch(
        &self,
        rects: &[Rect],
        along: Option<(&Track, Timing)>,
        animate_content: impl Fn(&CALayer, &S, &[Rect], Timing),
    ) {
        for (slot, node) in self.nodes.iter().enumerate() {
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
            if let Some(style) = style
                && (before.w, before.h) != (rect.w, rect.h)
            {
                boxes::update_size(&self.nodes[slot], &style, before, rect);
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
            let (rect, before) = self.shown[slot];
            if before == Some(*style) {
                continue;
            }
            if is_gradient(style) && !before.as_ref().is_some_and(is_gradient) {
                self.replace_with_gradient(slot);
            }
            boxes::apply_style(&self.nodes[slot], before, style, rect, colors);
            self.shown[slot].1 = Some(*style);
            stats.add(0);
        }
    }

    fn replace_with_gradient(&mut self, slot: usize) {
        let gradient = boxes::gradient_layer();
        gradient.setAnchorPoint(ORIGIN);
        set_rect(&gradient, self.shown[slot].0);
        let old = std::mem::replace(&mut self.nodes[slot], gradient);
        let group = &self.groups[slot / self.group_size];
        // SAFETY: the old node is in the group its slot put it in, and the new one in none.
        unsafe { group.replaceSublayer_with(&old, &self.nodes[slot]) };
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
                boxes::update_radius(&self.nodes[slot], style.corner_radius(), before, rect);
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
            let node = &self.nodes[slot];
            surfaces.show(node, style, images);
            let corners = before.unwrap_or_default().rounded();
            boxes::set_corners(node, style.corner_radius(), corners, style.rounded(), rect);
            node.setMasksToBounds(style.corner_radius() > 0.0);
            self.shown[slot].1 = Some(*style);
            stats.add(0);
        }
    }

    pub(super) fn reload(&self, images: &Images, surfaces: &mut ImageSurfaces) {
        for (node, (_, style)) in self.nodes.iter().zip(&self.shown) {
            if let Some(style) = style {
                surfaces.show(node, style, images);
            }
        }
    }
}

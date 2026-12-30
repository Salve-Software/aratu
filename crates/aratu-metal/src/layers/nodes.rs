//! The `CALayer`s that show a scene, called nodes to tell them from the layers of the scene.

use aratu_render::SyncStats;
use aratu_scene::Rect;
use objc2::rc::Retained;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_quartz_core::CALayer;

use super::holder::Along;
use crate::boxes;
use crate::slide;
use crate::tracks::{self, Timing};

pub(super) const ORIGIN: CGPoint = CGPoint { x: 0.0, y: 0.0 };
// As a power of two: groups of 16, or all of them in one.
const GROUPED: u32 = 4;
const TOGETHER: u32 = usize::BITS - 1;
const MAX_LOOSE: usize = 1 << GROUPED;

pub(super) fn new_node() -> Retained<CALayer> {
    let node = CALayer::new();
    node.setAnchorPoint(ORIGIN);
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

pub(crate) fn stretched(rect: Rect, [wider, taller]: [f32; 2]) -> Rect {
    if rect.w <= 0.0 && rect.h <= 0.0 {
        return rect;
    }
    Rect {
        w: (rect.w + wider).max(0.0),
        h: (rect.h + taller).max(0.0),
        ..rect
    }
}

// A hidden node stays where it was shown last, with the shape it had there.
pub(super) struct Node<S> {
    pub(super) layer: Retained<CALayer>,
    pub(super) rect: Rect,
    pub(super) is_hidden: bool,
    pub(super) content: Option<S>,
}

impl<S> Node<S> {
    pub(super) fn hidden() -> Self {
        let layer = new_node();
        layer.setHidden(true);
        Self {
            layer,
            rect: Rect::default(),
            is_hidden: true,
            content: None,
        }
    }

    fn hide(&mut self) -> bool {
        let was_shown = !std::mem::replace(&mut self.is_hidden, true);
        if was_shown {
            self.layer.setHidden(true);
        }
        was_shown
    }

    pub(super) fn set_rect(&mut self, rect: Rect, lift: f32, stats: &mut SyncStats) {
        let before = self.rect;
        self.show_without_moving(rect, lift, stats);
        if [before.x, before.y] != [self.rect.x, self.rect.y] {
            set_position(&self.layer, rect);
        }
    }

    pub(super) fn show_without_moving(&mut self, rect: Rect, lift: f32, stats: &mut SyncStats) {
        if is_empty(rect) {
            if self.hide() {
                stats.add(0);
            }
            return;
        }
        let was_hidden = std::mem::take(&mut self.is_hidden);
        let before = std::mem::replace(&mut self.rect, rect);
        if !was_hidden && before == rect {
            return;
        }
        if was_hidden {
            self.layer.setHidden(false);
        }
        if [before.w, before.h] != [rect.w, rect.h] {
            self.layer.setBounds(bounds_of(rect));
        }
        if was_hidden {
            slide::node_appeared(&self.layer, lift);
        } else {
            slide::rect_changed(&self.layer, before, rect);
        }
        stats.add(0);
    }

    pub(super) fn animate_stretch(
        &self,
        rect: Rect,
        along: Along<'_>,
        animate_content: impl Fn(&CALayer, &S, Rect, &[Rect], Timing),
    ) {
        let (Some((track, timing)), Some(content), true) =
            (along, &self.content, rect.w.max(rect.h) > 0.0)
        else {
            boxes::stop_sizes(&self.layer);
            self.layer.setHidden(self.is_hidden);
            return;
        };
        let places = track.places().iter();
        let sizes: Vec<Rect> = places.map(|place| stretched(rect, place.stretch)).collect();
        let bounds: Vec<CGRect> = sizes.iter().map(|size| bounds_of(*size)).collect();
        self.layer.setHidden(false);
        tracks::play_bounds(&self.layer, &bounds, timing);
        animate_content(&self.layer, content, rect, &sizes, timing);
    }
}

// The nodes of the first group have no layer around them while they are few.
struct Group<S> {
    layer: Option<Retained<CALayer>>,
    nodes: Vec<Node<S>>,
    hung_nodes: usize,
}

impl<S> Group<S> {
    fn new(height: Option<f64>) -> Self {
        let layer = height.map(|height| {
            let layer = new_node();
            layer.setZPosition(height);
            layer
        });
        Self {
            layer,
            nodes: Vec::new(),
            hung_nodes: 0,
        }
    }

    fn leave(self) {
        match self.layer {
            Some(layer) => layer.removeFromSuperlayer(),
            None => (self.nodes.iter()).for_each(|node| node.layer.removeFromSuperlayer()),
        }
    }
}

pub(crate) struct Nodes<S> {
    pub(super) container: Retained<CALayer>,
    lowest: f64,
    shift: u32,
    waits_for_sight: bool,
    groups: Vec<Option<Group<S>>>,
    unmade_groups: usize,
    slots: usize,
    loose: Vec<usize>,
    pub(super) made_around: Option<Rect>,
    pub(crate) lift: f32,
    is_smooth: bool,
}

impl<S> Nodes<S> {
    pub(super) fn new(container: &Retained<CALayer>, lowest: f64) -> Self {
        Self {
            container: container.clone(),
            lowest,
            shift: GROUPED,
            waits_for_sight: false,
            groups: Vec::new(),
            unmade_groups: 0,
            slots: 0,
            loose: Vec::new(),
            made_around: None,
            lift: 0.0,
            is_smooth: false,
        }
    }

    pub(super) fn made_in_sight(container: &Retained<CALayer>, lowest: f64) -> Self {
        Self {
            waits_for_sight: true,
            ..Self::new(container, lowest)
        }
    }

    pub(crate) fn ungrouped(container: &Retained<CALayer>, lowest: f64) -> Self {
        Self {
            shift: TOGETHER,
            ..Self::new(container, lowest)
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.slots
    }

    pub(super) fn get(&self, slot: usize) -> Option<&Node<S>> {
        let group = self.groups[slot >> self.shift].as_ref()?;
        Some(&group.nodes[slot & ((1 << self.shift) - 1)])
    }

    pub(super) fn get_mut(&mut self, slot: usize) -> Option<&mut Node<S>> {
        let group = self.groups[slot >> self.shift].as_mut()?;
        Some(&mut group.nodes[slot & ((1 << self.shift) - 1)])
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (usize, &Node<S>)> {
        let groups = self.groups.iter().enumerate();
        groups.flat_map(|(at, group)| {
            let nodes = group.iter().flat_map(|group| &group.nodes);
            (at << self.shift..).zip(nodes)
        })
    }

    pub(super) fn smooth_edges(&mut self) {
        self.is_smooth = true;
        for (_, node) in self.iter() {
            node.layer.setAllowsEdgeAntialiasing(true);
        }
    }

    pub(crate) fn node(&self, slot: usize) -> &CALayer {
        &self.get(slot).expect("a node made before").layer
    }

    pub(crate) fn clear(&mut self, slot: usize) {
        // SAFETY: clearing the contents is always allowed.
        unsafe { self.node(slot).setContents(None) };
    }

    pub(crate) fn is_hidden(&self, slot: usize) -> bool {
        self.get(slot).is_none_or(|node| node.is_hidden)
    }

    pub(crate) fn set_rect(&mut self, slot: usize, rect: Rect, stats: &mut SyncStats) {
        let lift = self.lift;
        if let Some(node) = self.get_mut(slot) {
            node.set_rect(rect, lift, stats);
        }
    }

    pub(crate) fn resize(&mut self, slots: usize) {
        for slot in slots..self.slots {
            if let Some(node) = self.get_mut(slot) {
                node.hide();
            }
        }
        if slots <= self.slots {
            return;
        }
        self.slots = slots;
        self.made_around = None;
        let last = (slots - 1) >> self.shift;
        for at in self.groups.len().saturating_sub(1)..=last {
            if at == self.groups.len() {
                self.groups.push(None);
                self.unmade_groups += 1;
                if !self.waits_for_sight {
                    self.make_group(at);
                }
            } else {
                self.fill_group(at);
            }
        }
    }

    pub(super) fn slots_of(&self, group: usize) -> std::ops::Range<usize> {
        let first = group << self.shift;
        first..first.saturating_add(1 << self.shift).min(self.slots)
    }

    pub(super) fn group_count(&self) -> usize {
        self.groups.len()
    }

    pub(super) fn is_made(&self, group: usize) -> bool {
        self.groups[group].is_some()
    }

    pub(super) fn has_all_made(&self) -> bool {
        self.unmade_groups == 0
    }

    pub(super) fn is_loose(&self) -> bool {
        self.slots <= MAX_LOOSE
    }

    pub(super) fn groups_made(&self) -> usize {
        self.groups.len() - self.unmade_groups
    }

    pub(super) fn make_group(&mut self, at: usize) {
        let height = (at > 0).then_some(self.lowest + at as f64);
        self.groups[at] = Some(Group::new(height));
        self.unmade_groups -= 1;
        self.fill_group(at);
    }

    pub(super) fn adopt(&mut self, first: Node<S>) {
        self.slots = 1;
        let nodes = vec![first];
        let group = Group {
            nodes,
            ..Group::new(None)
        };
        self.groups.push(Some(group));
        self.loose.push(0);
    }

    pub(crate) fn set_height(&self, slot: usize, height: f64) {
        self.node(slot).setZPosition(self.lowest + height);
    }

    fn fill_group(&mut self, at: usize) {
        let (count, is_smooth) = (self.slots_of(at).len(), self.is_smooth);
        if let Some(group) = &mut self.groups[at]
            && group.nodes.len() < count
        {
            let height = if at == 0 { self.lowest } else { 0.0 };
            group.nodes.resize_with(count, || {
                let node = Node::hidden();
                if height != 0.0 {
                    node.layer.setZPosition(height);
                }
                if is_smooth {
                    node.layer.setAllowsEdgeAntialiasing(true);
                }
                node
            });
            self.loose.push(at);
        }
    }

    pub(super) fn drop_group(&mut self, at: usize) {
        if let Some(group) = self.groups[at].take() {
            group.leave();
            self.unmade_groups += 1;
        }
    }

    // Core Animation takes note of each change of a layer that is on the screen, so new ones go
    // there when they are done.
    pub(crate) fn attach_new(&mut self) {
        for at in self.loose.drain(..) {
            let Some(group) = &mut self.groups[at] else {
                continue;
            };
            if group.layer.is_none() && group.nodes.len() > MAX_LOOSE {
                *group = Group {
                    nodes: std::mem::take(&mut group.nodes),
                    ..Group::new(Some(self.lowest))
                };
            }
            let around = group.layer.as_ref().unwrap_or(&self.container);
            for node in &group.nodes[group.hung_nodes..] {
                around.addSublayer(&node.layer);
            }
            if let Some(layer) = group.layer.as_ref().filter(|_| group.hung_nodes == 0) {
                self.container.addSublayer(layer);
            }
            group.hung_nodes = group.nodes.len();
        }
    }

    pub(crate) fn animate_stretch(
        &self,
        rects: &[Rect],
        along: Along<'_>,
        animate_content: impl Fn(&CALayer, &S, Rect, &[Rect], Timing),
    ) {
        for (slot, node) in self.iter() {
            let rect = rects.get(slot).copied().unwrap_or_default();
            node.animate_stretch(rect, along, &animate_content);
        }
    }
}

impl<S: Copy> Nodes<S> {
    pub(crate) fn content(&self, slot: usize) -> Option<S> {
        self.get(slot).and_then(|node| node.content)
    }

    pub(crate) fn set_content(&mut self, slot: usize, content: Option<S>) {
        if let Some(node) = self.get_mut(slot) {
            node.content = content;
        }
    }
}

//! Panes: groups of nodes that move and are clipped together, each with layers of its own.

use aratu_layout::Axis;
use aratu_reactive::{Effect, Scope, Signal};
use aratu_scene::{Clip, LayerId, Placement, Rect, Scene, Transform};
use rustc_hash::FxHashMap;

use super::box_stretch::BoxStretch;
use super::culling::PackedItem;
use super::dynamic::{KeyedChildren, ShowRegion};
use super::edge_watch::EdgeWatch;
use super::elastic::Elastic;
use super::end_anchor::EndAnchor;
use super::end_lag::EndLag;
use super::flights::Flight;
use super::indicator::Indicator;
use super::momentum::Momentum;
use super::pane_order::WaitingPanes;
use super::pinned::StickyRange;
use super::places::Places;
use super::pull::Pull;
use super::rows::Rows;
use super::travel::Travel;
use super::{Host, culling};
use crate::element::lists::KeyboardDismiss;
use crate::transition::Presence;

pub(super) struct Pane {
    pub(super) node: Option<usize>,
    pub(super) carried: Option<usize>,
    pub(super) parent: usize,
    pub(super) layers: PaneLayers,
    pub(super) waits_on: Option<Option<LayerId>>,
    pub(super) seal: Seal,
    pub(super) axis: Axis,
    pub(super) only_clips: bool,
    pub(super) is_locked: bool,
    pub(super) indicator: Option<Indicator>,
    pub(super) elastic: Option<Elastic>,
    pub(super) pull: Option<Pull>,
    pub(super) lag: Option<EndLag>,
    pub(super) end: Option<Box<EndAnchor>>,
    pub(super) scrolled: f64,
    pub(super) travel: Travel,
    pub(super) content_insets: [f32; 2],
    pub(super) base: f64,
    pub(super) rows: Option<Box<Rows>>,
    pub(super) region: Option<Box<ShowRegion>>,
    pub(super) keyed: Option<Box<KeyedChildren>>,
    pub(super) offset: [f32; 2],
    pub(super) layout_shift: [f32; 2],
    pub(super) opacity: f32,
    pub(super) total_opacity: f32,
    pub(super) owner: Option<Scope>,
    pub(super) origin: [f32; 2],
    corner: [f32; 2],
    pub(super) clip: Option<Clip>,
    pub(super) needs_travel: bool,
    pub(super) is_exiting: bool,
    pub(super) is_replaced: bool,
    pub(super) presence: Option<Presence>,
    pub(super) flight: Option<Box<Flight>>,
    pub(super) momentum: Momentum,
    pub(super) released_at: Option<f64>,
    pub(super) position: Option<Signal<f64>>,
    pub(super) position_effect: Option<Effect>,
    pub(super) published_offset: f64,
    pub(super) watches: Box<[EdgeWatch]>,
    pub(super) overlay: Option<usize>,
    pub(super) mask: Option<usize>,
    pub(super) shape: Option<usize>,
    pub(super) transform_values: Option<BoxTransform>,
    pub(super) stretch: Option<Box<BoxStretch>>,
    pub(super) closed: f32,
    pub(super) transform: Transform,
    pub(super) culls: bool,
    pub(super) drawn_area: Option<Rect>,
    pub(super) spread: Option<Rect>,
    pub(super) strides: [f32; 2],
    pub(super) culled_items: Vec<PackedItem>,
    pub(super) scale: f32,
    pub(super) detail: f32,
    pub(super) paged: bool,
    pub(super) keyboard_dismiss: KeyboardDismiss,
    pub(super) stick: Option<StickyRange>,
}

// Whether what comes next in a pane may go to its last layer, under the panes opened since.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Seal {
    Open,
    UnlessItSpreads,
    Closed,
}

#[derive(Clone, Copy)]
pub(super) struct BoxTransform {
    pub(super) scale: f32,
    pub(super) radians: f32,
    pub(super) slide: [f32; 2],
}

impl BoxTransform {
    pub(super) const AT_REST: Self = Self {
        scale: 1.0,
        radians: 0.0,
        slide: [0.0, 0.0],
    };
}

#[derive(Default)]
pub(super) struct PaneLayers {
    pub(super) first: Option<LayerId>,
    rest: Vec<LayerId>,
}

impl PaneLayers {
    pub(super) fn last(&self) -> Option<LayerId> {
        self.rest.last().copied().or(self.first)
    }

    fn push(&mut self, layer: LayerId) {
        match self.first {
            None => self.first = Some(layer),
            Some(_) => self.rest.push(layer),
        }
    }

    pub(super) fn put_last_first(&mut self) {
        if let Some(last) = self.rest.pop() {
            self.rest.splice(0..0, self.first.replace(last));
        }
    }

    pub(super) fn put_last_after(&mut self, under: LayerId) {
        let place = self.rest.iter().position(|layer| *layer == under);
        if let Some(last) = self.rest.pop() {
            let place = place.map_or(0, |at| at + 1).min(self.rest.len());
            self.rest.insert(place, last);
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.first.into_iter().chain(self.rest.iter().copied())
    }

    pub(super) fn take_extra(&mut self) -> Vec<LayerId> {
        std::mem::take(&mut self.rest)
    }
}

impl Pane {
    fn is_region(&self) -> bool {
        let is_dynamic = self.region.is_some() || self.keyed.is_some();
        is_dynamic && self.node.is_none() && self.carried.is_none()
    }

    pub(super) fn shift(&self) -> [f32; 2] {
        let ([x, y], [across, down]) = (self.offset, self.layout_shift);
        [x + across, y + down]
    }

    pub(super) fn shown_opacity(&self) -> f32 {
        if self.is_replaced { 0.0 } else { self.opacity }
    }

    pub(super) fn placement(&self, corner: [f32; 2]) -> Placement {
        Placement {
            offset: [self.origin[0] + corner[0], self.origin[1] + corner[1]],
            stretch: [0.0, 0.0],
            transform: self.transform,
            opacity: self.total_opacity,
            clip: self.clip,
        }
    }

    fn new(node: Option<usize>, parent: usize) -> Self {
        Self {
            node,
            carried: None,
            parent,
            layers: PaneLayers::default(),
            waits_on: None,
            seal: Seal::Open,
            axis: Axis::Vertical,
            only_clips: false,
            is_locked: false,
            indicator: None,
            elastic: None,
            pull: None,
            lag: None,
            end: None,
            scrolled: 0.0,
            travel: Travel::default(),
            content_insets: [0.0, 0.0],
            base: 0.0,
            rows: None,
            region: None,
            keyed: None,
            offset: [0.0, 0.0],
            layout_shift: [0.0, 0.0],
            opacity: 1.0,
            total_opacity: 1.0,
            owner: None,
            origin: [0.0, 0.0],
            corner: [0.0, 0.0],
            clip: None,
            needs_travel: true,
            is_exiting: false,
            is_replaced: false,
            presence: None,
            flight: None,
            momentum: Momentum::default(),
            released_at: None,
            position: None,
            position_effect: None,
            published_offset: 0.0,
            watches: Box::default(),
            overlay: None,
            mask: None,
            shape: None,
            transform_values: None,
            stretch: None,
            closed: 0.0,
            transform: Transform::IDENTITY,
            culls: false,
            drawn_area: None,
            spread: None,
            strides: [0.0, 0.0],
            culled_items: Vec::new(),
            scale: 1.0,
            detail: 1.0,
            paged: false,
            keyboard_dismiss: KeyboardDismiss::Never,
            stick: None,
        }
    }
}

#[derive(Default)]
pub(super) struct PaneOfLayer(Vec<Option<usize>>);

impl PaneOfLayer {
    pub(super) fn get(&self, layer: LayerId) -> Option<usize> {
        *self.0.get(layer.index())?
    }

    pub(super) fn insert(&mut self, layer: LayerId, pane: usize) {
        let at = layer.index();
        if at >= self.0.len() {
            self.0.resize(at + 1, None);
        }
        self.0[at] = Some(pane);
    }

    pub(super) fn remove(&mut self, layer: LayerId) {
        if let Some(pane) = self.0.get_mut(layer.index()) {
            *pane = None;
        }
    }
}

#[derive(Default)]
pub(super) struct Panes {
    pub(super) all: Vec<Pane>,
    pub(super) free: Vec<usize>,
    pub(super) order: Vec<usize>,
    pub(super) scrollers: Vec<usize>,
    pub(super) measured: Vec<usize>,
    pub(super) of_node: Places,
    pub(super) moved: Places,
    pub(super) of_layer: PaneOfLayer,
    pub(super) waiting: WaitingPanes,
    pub(super) painted: Vec<u32>,
    pub(super) mounting: Option<Scope>,
}

impl Panes {
    // Layers are written from the corner of the element they move with, so that moving it writes
    // nothing again.
    pub(super) fn corner(&self, mut pane: usize) -> [f32; 2] {
        while pane != 0 && self[pane].node.or(self[pane].carried).is_none() {
            pane = self[pane].parent;
        }
        self[pane].corner
    }

    pub(super) fn corner_of(&self, layer: LayerId) -> [f32; 2] {
        let pane = self.of_layer.get(layer);
        pane.map_or([0.0, 0.0], |pane| self.corner(pane))
    }

    pub(super) fn has_corner(&self, node: usize) -> bool {
        let scrolls = |pane: usize| self[pane].node.is_some();
        self.moved.get(node).is_some() || self.of_node.get(node).is_some_and(scrolls)
    }

    pub(super) fn set_corner(&mut self, node: usize, corner: [f32; 2]) -> bool {
        let inside = self
            .of_node
            .get(node)
            .filter(|pane| self[*pane].node.is_some());
        let mut has_moved = false;
        for pane in self.moved.get(node).into_iter().chain(inside) {
            let before = std::mem::replace(&mut self[pane].corner, corner);
            has_moved |= before != corner;
        }
        has_moved
    }
}

impl std::ops::Index<usize> for Panes {
    type Output = Pane;

    fn index(&self, pane: usize) -> &Pane {
        &self.all[pane]
    }
}

impl std::ops::IndexMut<usize> for Panes {
    fn index_mut(&mut self, pane: usize) -> &mut Pane {
        &mut self.all[pane]
    }
}

impl Host {
    pub(super) fn layer_for(&mut self, scene: &mut Scene, pane: usize) -> LayerId {
        self.layer_under(scene, pane, Seal::Closed)
    }

    pub(super) fn layer_under(&mut self, scene: &mut Scene, pane: usize, seal: Seal) -> LayerId {
        let layer = match self.panes[pane].layers.last() {
            Some(layer) if self.panes[pane].seal < seal => layer,
            _ => {
                let layer = self.insert_layer_over(scene, pane);
                self.add_layer(layer, pane);
                let pane = &mut self.panes[pane];
                pane.seal = Seal::Open;
                pane.needs_travel = true;
                layer
            }
        };
        self.panes.painted[layer.index()] += 1;
        layer
    }

    pub(super) fn add_layer(&mut self, layer: LayerId, pane: usize) {
        self.stop_waiting(pane);
        let at = layer.index();
        if at >= self.panes.painted.len() {
            self.panes.painted.resize(at + 1, 0);
        }
        self.panes.painted[at] = 0;
        self.give_layer(layer, pane);
        self.panes[pane].layers.push(layer);
        self.pending.scroll = true;
    }

    pub(super) fn give_layer(&mut self, layer: LayerId, pane: usize) {
        self.panes.of_layer.insert(layer, pane);
        self.masks.are_due |= self.masks.are_any();
    }

    pub(super) fn leave_layer(&mut self, scene: &mut Scene, layer: LayerId) {
        let Some(painted) = self.panes.painted.get_mut(layer.index()) else {
            return;
        };
        *painted = painted.saturating_sub(1);
        if *painted > 0 {
            return;
        }
        let Some(pane) = self.panes.of_layer.get(layer) else {
            return;
        };
        let Pane { layers, seal, .. } = &mut self.panes.all[pane];
        let Some(at) = layers.rest.iter().position(|one| *one == layer) else {
            return;
        };
        if at + 1 == layers.rest.len() {
            *seal = Seal::Closed;
        }
        layers.rest.remove(at);
        self.remove_layer(scene, layer);
    }

    fn pane_around_regions(&self, mut pane: usize) -> usize {
        while self.panes[pane].is_region() && !self.overlays.is_pane(self.panes[pane].parent) {
            pane = self.panes[pane].parent;
        }
        pane
    }

    pub(super) fn overlay_around(&self, pane: usize) -> Option<usize> {
        let pane = self.pane_around_regions(pane);
        let is_overlay = pane != 0 && self.panes[self.panes[pane].parent].overlay == Some(pane);
        is_overlay.then_some(pane).or(self.panes[pane].overlay)
    }

    pub(super) fn overlay_pane(&mut self, scene: &mut Scene, pane: usize) -> usize {
        if let Some(overlay) = self.overlay_around(pane) {
            return overlay;
        }
        let pane = self.pane_around_regions(pane);
        let seal = self.panes[pane].seal;
        let overlay = self.open_pane(scene, None, pane);
        self.panes[overlay].owner = self.panes[pane].owner;
        self.panes[pane].seal = seal;
        self.panes[pane].overlay = Some(overlay);
        overlay
    }

    pub(super) fn overlay_layer(
        &mut self,
        scene: &mut Scene,
        overlay: usize,
        at: usize,
    ) -> LayerId {
        if let Some(layer) = self.panes[overlay].layers.iter().nth(at) {
            return layer;
        }
        let layer = self.insert_layer_over(scene, overlay);
        self.add_layer(layer, overlay);
        layer
    }

    pub(super) fn layers_by_pane(
        &self,
        scene: &Scene,
        outer: usize,
    ) -> FxHashMap<usize, Vec<LayerId>> {
        let mut inside: FxHashMap<usize, Vec<LayerId>> = FxHashMap::default();
        for layer in scene.order() {
            let owner = self.panes.of_layer.get(*layer);
            let parent = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
            let mut panes = std::iter::successors(owner, parent);
            if let Some(pane) = panes.find(|pane| *pane != 0 && self.panes[*pane].parent == outer) {
                inside.entry(pane).or_default().push(*layer);
            }
        }
        inside
    }

    pub(super) fn content_node(&self, pane: usize) -> usize {
        let pane = &self.panes[pane];
        let region = pane.region.as_ref().map(|region| region.wrapper);
        let keyed = pane.keyed.as_ref().map(|keyed| keyed.container);
        let own = pane.node.or(pane.carried).or(pane.shape).or(region);
        let own = own.or(keyed);
        own.unwrap_or(0)
    }

    pub(super) fn open_root_pane(&mut self, scene: &mut Scene) {
        let root = self.add_pane(None, 0);
        self.first_layer(scene, root);
    }

    pub(super) fn open_pane(&mut self, scene: &Scene, node: Option<usize>, parent: usize) -> usize {
        let spot = self.spot_over(scene, parent);
        let pane = self.add_pane(node, parent);
        self.wait_at(pane, spot);
        pane
    }

    pub(super) fn open_pane_of(&mut self, scene: &Scene, node: usize, around: usize) -> usize {
        let own = self.open_pane(scene, None, around);
        self.panes.moved.set(node, own);
        self.panes[own].carried = Some(node);
        own
    }

    pub(super) fn open_pane_over_all(&mut self, scene: &Scene) -> usize {
        let (spot, seal) = (self.spot_over_all(scene), self.panes[0].seal);
        let pane = self.add_pane(None, 0);
        self.panes[0].seal = seal;
        self.wait_at(pane, spot);
        pane
    }

    fn add_pane(&mut self, node: Option<usize>, parent: usize) -> usize {
        let mut pane = Pane::new(node, parent);
        let within = self.panes.all.get(parent).is_some_and(|outer| outer.culls);
        pane.culls = culling::may_cull() && (node.is_some() || within);
        pane.owner = if self.panes.all.is_empty() {
            None
        } else {
            self.panes.mounting.or(self.panes[parent].owner)
        };
        let index = if let Some(index) = self.panes.free.pop() {
            self.panes[index] = pane;
            index
        } else {
            self.panes.all.push(pane);
            self.panes.all.len() - 1
        };
        if index != parent {
            self.panes[parent].seal = Seal::Closed;
        }
        self.panes.order.push(index);
        if node.is_some() {
            self.panes.scrollers.push(index);
        }
        index
    }

    pub(super) fn set_offset(&mut self, pane: usize, by: [f32; 2]) {
        if self.panes[pane].offset != by {
            self.panes[pane].offset = by;
            self.pending.scroll = true;
        }
    }

    pub(super) fn set_opacity(&mut self, pane: usize, opacity: f32) {
        if self.panes[pane].opacity != opacity {
            self.panes[pane].opacity = opacity;
            self.pending.scroll = true;
        }
    }

    pub(super) fn set_scale(&mut self, pane: usize, by: f32) {
        if let Some(turn) = &mut self.panes[pane].transform_values
            && turn.scale != by
        {
            turn.scale = by;
            self.pending.scroll = true;
        }
    }

    pub(super) fn set_rotation(&mut self, pane: usize, radians: f32) {
        if let Some(turn) = &mut self.panes[pane].transform_values
            && turn.radians != radians
        {
            turn.radians = radians;
            self.pending.scroll = true;
        }
    }

    pub(super) fn set_slide(&mut self, pane: usize, by: [f32; 2]) {
        if let Some(turn) = &mut self.panes[pane].transform_values
            && turn.slide != by
        {
            turn.slide = by;
            self.pending.scroll = true;
        }
    }

    pub(super) fn close_pane(&mut self, scene: &mut Scene, pane: usize) {
        if let Some(overlay) = self.panes[pane].overlay.take() {
            self.close_pane(scene, overlay);
        }
        self.stop_waiting(pane);
        if let Some(thumb) = self.panes[pane].indicator.take() {
            self.remove_layer(scene, thumb.layer);
        }
        let layers = std::mem::take(&mut self.panes[pane].layers);
        let stretched = self.panes[pane].stretched_layers();
        self.panes[pane].stretch = None;
        for layer in layers.iter().chain(stretched.into_iter().flatten()) {
            self.remove_layer(scene, layer);
        }
        self.panes.order.retain(|listed| *listed != pane);
        self.panes.scrollers.retain(|listed| *listed != pane);
        self.motions.glides.retain(|glide| glide.pane != pane);
        self.panes.measured.retain(|listed| *listed != pane);
        self.panes[pane] = Pane::new(None, 0);
        if let Some(motion) = self.motions.by_pane.get_mut(pane) {
            *motion = None;
        }
        self.panes.free.push(pane);
        self.cancel_drags_in(pane);
    }
}

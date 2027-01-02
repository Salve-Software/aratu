//! Panes: groups of nodes that move and are clipped together, each with layers of its own.

mod hidden;
pub(super) mod marks;

use std::rc::Rc;

use aratu_layout::Axis;
use aratu_reactive::Scope;
use aratu_scene::{LayerId, Placement, Rect, Scene};
use rustc_hash::FxHashMap;

use super::box_stretch::BoxStretch;
use super::culling::PackedItem;
use super::dynamic::{KeyedChildren, ShowRegion};
use super::edge_watch::EdgeWatch;
use super::end_anchor::EndAnchor;
use super::end_lag::EndLag;
use super::flights::Flight;
use super::nodes::Reach;
use super::pane_order::WaitingPanes;
use super::pinned::StickyRange;
use super::places::Places;
use super::pull::Pull;
use super::rows::Rows;
use super::way::Way;
use super::{Host, compact, culling};
use crate::Insets;
use crate::element::lists::{KeyboardDismiss, ReadInsets};
use crate::element::motion::are_any_mapped;
use crate::element::props::Prop;
use crate::transition::Presence;
use marks::PaneMarks;

pub(super) struct Pane {
    pub(super) node: Option<usize>,
    pub(super) carried: Option<usize>,
    pub(super) parent: usize,
    pub(super) layers: PaneLayers,
    pub(super) waits_on: Option<Option<LayerId>>,
    pub(super) seal: Seal,
    pub(super) way: Way,
    pub(super) across: Option<Box<Way>>,
    pub(super) only_clips: bool,
    pub(super) is_locked: bool,
    pub(super) pull: Option<Pull>,
    pub(super) lag: Option<Box<EndLag>>,
    pub(super) end: Option<Box<EndAnchor>>,
    pub(super) rows: Option<Box<Rows>>,
    pub(super) region: Option<Box<ShowRegion>>,
    pub(super) keyed: Option<Box<KeyedChildren>>,
    pub(super) offset: [f32; 2],
    pub(super) layout_shift: [f32; 2],
    pub(super) opacity: f32,
    pub(super) owner: Option<Scope>,
    corner: [f32; 2],
    pub(super) place: Placement,
    pub(super) needs_travel: bool,
    pub(super) is_exiting: bool,
    pub(super) is_replaced: bool,
    pub(super) presence: Option<Presence>,
    pub(super) flight: Option<Box<Flight>>,
    pub(super) watches: Box<[EdgeWatch]>,
    pub(super) overlay: Option<usize>,
    pub(super) mask: Option<usize>,
    pub(super) shape: Option<usize>,
    pub(super) transform_values: Option<BoxTransform>,
    pub(super) map: Option<Box<[f32; 6]>>,
    pub(super) stretch: Option<Box<BoxStretch>>,
    pub(super) closed: f32,
    pub(super) clip_radius: f32,
    pub(super) culls: bool,
    pub(super) drawn_area: Option<Rect>,
    pub(super) spread: Option<Rect>,
    pub(super) strides: [f32; 2],
    pub(super) culled_items: Vec<PackedItem>,
    pub(super) scale: f32,
    pub(super) detail: f32,
    pub(super) keyboard_dismiss: KeyboardDismiss,
    pub(super) stick: Option<StickyRange>,
    pub(super) holds_panes: bool,
    pub(super) is_put_away: bool,
    pub(super) is_only_to_float: bool,
    is_followed: bool,
    is_closed: bool,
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
    pub(super) scale: [f32; 2],
    pub(super) radians: f32,
    pub(super) slide: [f32; 2],
}

impl BoxTransform {
    pub(super) const AT_REST: Self = Self {
        scale: [1.0, 1.0],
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

    pub(super) fn moved_by(&self, frame: Option<Rect>) -> [f32; 2] {
        let [x, y] = self.shift();
        let slide = self.transform_values.zip(frame);
        slide.map_or([x, y], |(BoxTransform { slide, .. }, frame)| {
            [x + slide[0] * frame.w, y + slide[1] * frame.h]
        })
    }

    pub(super) fn own_map(&self) -> Option<&[f32; 6]> {
        self.map.as_deref().filter(|_| are_any_mapped())
    }

    pub(super) fn shown_opacity(&self) -> f32 {
        let opacity = if self.is_replaced { 0.0 } else { self.opacity };
        opacity.clamp(0.0, 1.0)
    }

    pub(super) fn placement(&self, [x, y]: [f32; 2]) -> Placement {
        let [left, top] = self.place.offset;
        Placement {
            offset: [left + x, top + y],
            ..self.place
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
            way: Way::new(Axis::Vertical),
            across: None,
            only_clips: false,
            is_locked: false,
            pull: None,
            lag: None,
            end: None,
            rows: None,
            region: None,
            keyed: None,
            offset: [0.0, 0.0],
            layout_shift: [0.0, 0.0],
            opacity: 1.0,
            owner: None,
            corner: [0.0, 0.0],
            place: Placement::default(),
            needs_travel: true,
            is_exiting: false,
            is_replaced: false,
            presence: None,
            flight: None,
            watches: Box::default(),
            overlay: None,
            mask: None,
            shape: None,
            transform_values: None,
            map: None,
            stretch: None,
            closed: 0.0,
            clip_radius: 0.0,
            culls: false,
            drawn_area: None,
            spread: None,
            strides: [0.0, 0.0],
            culled_items: Vec::new(),
            scale: 1.0,
            detail: 1.0,
            keyboard_dismiss: KeyboardDismiss::Never,
            stick: None,
            holds_panes: false,
            is_put_away: false,
            is_only_to_float: false,
            is_followed: false,
            is_closed: false,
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
    free: Vec<usize>,
    closed: Vec<usize>,
    pub(super) order: Vec<usize>,
    pub(super) scrollers: Vec<usize>,
    pub(super) followed: Vec<usize>,
    pub(super) measured: Vec<usize>,
    insets_within: FxHashMap<usize, ReadInsets>,
    pub(super) marks: PaneMarks,
    pub(super) of_node: Places,
    pub(super) moved: Places,
    pub(super) of_layer: PaneOfLayer,
    pub(super) waiting: WaitingPanes,
    pub(super) painted: Vec<u32>,
    pub(super) mounting: Option<Scope>,
}

impl Panes {
    // The lists leave out at once all that closed since the last time. Until then each of those is in
    // them, with nothing in it, and its slot is not taken again.
    pub(super) fn drop_closed(&mut self) {
        if self.closed.is_empty() {
            return;
        }
        let of_scrollers = [&mut self.scrollers, &mut self.followed, &mut self.measured];
        for listed in of_scrollers.into_iter().chain([&mut self.order]) {
            listed.retain(|pane| !self.all[*pane].is_closed);
        }
        self.free.append(&mut self.closed);
    }

    // The next panes take the slots that come first.
    pub(super) fn sort_free_slots(&mut self) {
        compact::sort_free_slots(self.all.len(), &mut self.free);
    }

    pub(super) fn give_back_slots(&mut self) -> usize {
        let end = compact::used_len(&compact::vacant_slots(self.all.len(), &self.free));
        compact::truncate(&mut self.all, end);
        self.marks.truncate(end);
        self.free.retain(|pane| *pane < end);
        self.free.shrink_to_fit();
        end
    }

    // One that has rows or a thumb, or that tells the app how far it went, is looked at in each flush.
    pub(super) fn follow(&mut self, pane: usize) {
        if !std::mem::replace(&mut self[pane].is_followed, true) {
            self.followed.push(pane);
        }
    }

    pub(super) fn set_insets_within(&mut self, pane: usize, insets: Option<ReadInsets>) {
        if let Some(insets) = insets {
            self.insets_within.insert(pane, insets);
        } else if !self.insets_within.is_empty() {
            self.insets_within.remove(&pane);
        }
    }

    // Those of what is around what scrolls, up to what scrolls the same way.
    pub(super) fn insets_around(&self, pane: usize) -> Option<Prop<Insets>> {
        if self.insets_within.is_empty() || !self[pane].may_go_down() {
            return None;
        }
        let outward = |pane: &usize| Some(self[*pane].parent).filter(|_| *pane != 0);
        let mut around = std::iter::successors(outward(&pane), outward);
        let ends =
            |pane: &usize| self.insets_within.contains_key(pane) || self[*pane].may_go_down();
        let insets = Rc::clone(self.insets_within.get(&around.find(ends)?)?);
        Some(Prop::Reactive(Box::new(move || insets())))
    }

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

    pub(super) fn are_any_of(&self, node: usize) -> bool {
        self.moved.has(node) || self.of_node.has(node)
    }

    pub(super) fn set_corner(&mut self, node: usize, corner: [f32; 2]) -> bool {
        let inside = self
            .of_node
            .get(node)
            .filter(|pane| self[*pane].node.is_some());
        let mut has_moved = false;
        for pane in self.moved.get(node).into_iter().chain(inside) {
            let before = std::mem::replace(&mut self[pane].corner, corner);
            if before != corner {
                self.marks.ask_for_all_in(pane);
                has_moved = true;
            }
        }
        has_moved
    }
}

impl Host {
    pub(super) fn follow_placed(&mut self, node: usize, has_moved: bool) {
        if let Some(pane) = self.panes.of_node.get(node) {
            self.panes[pane].needs_travel = true;
            if self.nodes.reach[node] != Reach::Outside {
                self.panes[pane].forget_end_of_content();
            }
            self.place_again_if(pane, self.panes[pane].node.is_some());
        }
        if let Some(pane) = self.panes.moved.get(node) {
            let is_turned = self.panes[pane].transform_values.is_some();
            if is_turned {
                self.panes[pane].spread = None;
            }
            self.place_again_if(pane, is_turned || has_moved);
        }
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
                pane.forget_end_of_content();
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
        if self.panes[pane].node.is_some() {
            self.place_all_in(pane);
        } else {
            self.place_again(pane);
        }
    }

    pub(super) fn give_layer(&mut self, layer: LayerId, pane: usize) {
        self.panes.of_layer.insert(layer, pane);
        self.masks.are_due |= self.masks.are_any();
    }

    #[inline]
    pub(super) fn leave_layer(&mut self, scene: &mut Scene, layer: LayerId) {
        let Some(painted) = self.panes.painted.get_mut(layer.index()) else {
            return;
        };
        *painted = painted.saturating_sub(1);
        if *painted == 0 {
            self.drop_empty_layer(scene, layer);
        }
    }

    #[inline(never)]
    fn drop_empty_layer(&mut self, scene: &mut Scene, layer: LayerId) {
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

    pub(super) fn is_overlay(&self, pane: usize) -> bool {
        pane != 0 && self.panes[self.panes[pane].parent].overlay == Some(pane)
    }

    pub(super) fn overlay_around(&self, pane: usize) -> Option<usize> {
        let pane = self.pane_around_regions(pane);
        let is_overlay = self.is_overlay(pane);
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
        self.panes.marks.add_new(index);
        if index != parent {
            self.panes[parent].seal = Seal::Closed;
            self.panes[parent].holds_panes = true;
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
            self.place_again(pane);
        }
    }

    pub(super) fn set_opacity(&mut self, pane: usize, opacity: f32) {
        if self.panes[pane].opacity != opacity {
            self.panes[pane].opacity = opacity;
            self.place_again(pane);
        }
    }

    pub(super) fn set_scale(&mut self, pane: usize, by: [f32; 2]) {
        if let Some(turn) = &mut self.panes[pane].transform_values
            && turn.scale != by
        {
            turn.scale = by;
            self.place_again(pane);
        }
    }

    pub(super) fn set_rotation(&mut self, pane: usize, radians: f32) {
        if let Some(turn) = &mut self.panes[pane].transform_values
            && turn.radians != radians
        {
            turn.radians = radians;
            self.place_again(pane);
        }
    }

    pub(super) fn set_slide(&mut self, pane: usize, by: [f32; 2]) {
        if let Some(turn) = &mut self.panes[pane].transform_values
            && turn.slide != by
        {
            turn.slide = by;
            self.place_again(pane);
        }
    }

    pub(super) fn set_map(&mut self, pane: usize, map: [f32; 6]) {
        if !are_any_mapped() {
            return;
        }
        match &mut self.panes[pane].map {
            Some(own) if **own == map => return,
            Some(own) => **own = map,
            none => *none = Some(Box::new(map)),
        }
        self.place_again(pane);
    }

    pub(super) fn set_clip_radius(&mut self, pane: usize, radius: f32) {
        if self.panes[pane].clip_radius != radius {
            self.panes[pane].clip_radius = radius;
            self.place_again(pane);
        }
    }

    pub(super) fn close_pane(&mut self, scene: &mut Scene, pane: usize) {
        if let Some(overlay) = self.panes[pane].overlay.take() {
            self.close_pane(scene, overlay);
        }
        self.stop_waiting(pane);
        self.renew_indicators(scene, pane, [None; 2]);
        let layers = std::mem::take(&mut self.panes[pane].layers);
        let stretched = self.panes[pane].stretched_layers();
        self.panes[pane].stretch = None;
        for layer in layers.iter().chain(stretched.into_iter().flatten()) {
            self.remove_layer(scene, layer);
        }
        self.motions.glides.retain(|glide| glide.pane != pane);
        self.panes.set_insets_within(pane, None);
        self.panes[pane] = Pane {
            is_closed: true,
            ..Pane::new(None, 0)
        };
        self.motions.forget(pane);
        self.panes.closed.push(pane);
        self.cancel_drags_in(pane);
    }
}

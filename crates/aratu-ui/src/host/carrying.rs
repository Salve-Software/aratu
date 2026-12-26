//! What an element paints, carried from one pane to another: to one of its own once it moves or
//! fades, or to that of the element that it is put in. From then on it is painted over what comes
//! after it in the flow.

use aratu_scene::{LayerId, Scene};

use super::Host;
use super::culling::CulledItem;
use super::nodes::{ROOT, Touched};
use super::panes::Seal;

impl Host {
    pub(super) fn painted_in(&self, node: usize) -> usize {
        let mut at = node;
        loop {
            let apart = self.panes.moved.get(at).or(self.floats.overlay_of(at));
            if let Some(own) = apart.or(self.masks.pane_of(at)) {
                return own;
            }
            let Some(around) = self.nodes.tree.parent(at) else {
                return self.pane_of_root(at);
            };
            if let Some(inside) = self.panes.of_node.get(around) {
                return inside;
            }
            at = around;
        }
    }

    fn pane_of_root(&self, root: usize) -> usize {
        let over_app = self.overlays.root().filter(|over| over.node == root);
        match over_app {
            Some(over) => over.pane,
            None if root == ROOT => 0,
            None => self.edits.aside.pane().unwrap_or(0),
        }
    }

    pub(super) fn pane_inside(&self, node: usize) -> usize {
        let inside = self.panes.of_node.get(node);
        inside.unwrap_or_else(|| self.painted_in(node))
    }

    pub(super) fn give_pane(&mut self, scene: &mut Scene, node: usize) -> usize {
        if let Some(own) = self.panes.moved.get(node) {
            return own;
        }
        let around = self.painted_in(node);
        let own = self.open_pane_of(scene, node, around);
        self.floats.give_pane(node, own);
        if self.nodes.touched[node] == Touched::No {
            self.nodes.touched[node] = Touched::InPlace;
            self.nodes.in_place.push(self.node_ref(node));
        }
        self.carry_inside(scene, node, own);
        own
    }

    pub(super) fn carry(&mut self, scene: &mut Scene, node: usize, to: usize) {
        if self.floats.overlay_of(node).is_some() {
            self.carry_float(scene, node, to);
        } else if let Some(own) = self.panes.moved.get(node) {
            self.touch_in_place(node);
            self.adopt_pane(scene, own, to);
        } else {
            self.carry_inside(scene, node, to);
        }
    }

    pub(super) fn carry_inside(&mut self, scene: &mut Scene, root: usize, to: usize) {
        if !self.drafts.is_waiting(root) {
            self.carry_own(scene, root, to);
            self.carry_content(scene, root, to);
        }
    }

    pub(super) fn carry_content(&mut self, scene: &mut Scene, root: usize, to: usize) {
        self.carry_label(scene, root, to);
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            if self.drafts.is_waiting(node) || self.masks.holds(node) {
                continue;
            }
            let is_moved = self.panes.moved.get(node).is_some();
            if node != root {
                if is_moved || self.floats.overlay_of(node).is_some() {
                    self.carry(scene, node, to);
                    continue;
                }
                self.carry_own(scene, node, to);
                self.carry_label(scene, node, to);
            }
            self.touch_in_place(node);
            if let Some(inside) = self.panes.of_node.get(node) {
                self.adopt_pane(scene, inside, to);
                self.touch_inside(node);
                if self.panes[inside].node.is_none() {
                    self.carry_floats_of_region(scene, node, to);
                }
                continue;
            }
            let first = pending.len();
            pending.extend(self.nodes.tree.children(node));
            pending[first..].reverse();
        }
        self.pending.lifted = true;
        self.place_again(to);
    }

    fn carry_floats_of_region(&mut self, scene: &mut Scene, region: usize, to: usize) {
        if self.floats.is_empty() {
            return;
        }
        let mut pending: Vec<usize> = self.nodes.tree.children(region).collect();
        while let Some(node) = pending.pop() {
            if self.floats.holds(node) {
                self.carry(scene, node, to);
            } else if !(self.panes.has_corner(node) || self.masks.holds(node)) {
                pending.extend(self.nodes.tree.children(node));
            }
        }
    }

    // What is in a pane with no corner of its own is written from another one now.
    pub(super) fn touch_inside(&mut self, root: usize) {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            self.touch_in_place(node);
            if node == root || !self.panes.has_corner(node) {
                pending.extend(self.nodes.tree.children(node));
            }
        }
    }

    fn carry_own(&mut self, scene: &mut Scene, node: usize, to: usize) {
        let mut left: [Option<LayerId>; 3] = [None; 3];
        if self.layer_of_quads(node).is_some() {
            let seal = if self.has_shadow_around(node) {
                Seal::UnlessItSpreads
            } else {
                Seal::Closed
            };
            let layer = self.layer_under(scene, to, seal);
            left[0] = self.move_box(scene, node, layer);
        }
        if self.pictures.of_node.get(node).is_some() {
            let layer = self.layer_for(scene, to);
            left[1] = self.move_picture(scene, node, layer);
            self.set_pane_of_picture(node, to);
            self.track_item(to, CulledItem::Image(node));
        }
        if self.native_views.has(node) {
            left[2] = self.move_native_view(scene, node, to);
        }
        for layer in left.into_iter().flatten() {
            self.leave_layer(scene, layer);
        }
    }

    fn carry_label(&mut self, scene: &mut Scene, node: usize, to: usize) {
        let Some(label) = self.labels.of_node.get(node) else {
            return;
        };
        let layer = self.layer_for(scene, to);
        let left = self.move_label(scene, node, layer);
        if let Some(place) = &mut self.labels.spots[label].place {
            place.pane = to;
        }
        self.track_item(to, CulledItem::Text(label));
        self.move_marks(scene, node, layer);
        if let Some(layer) = left {
            self.leave_layer(scene, layer);
        }
    }

    pub(super) fn adopt_pane(&mut self, scene: &mut Scene, pane: usize, to: usize) {
        self.first_layer(scene, to);
        self.panes[pane].parent = to;
        self.panes[to].holds_panes = true;
        self.raise_in(scene, pane, to);
        self.panes[to].seal = Seal::Closed;
        self.masks.are_due |= self.masks.are_any();
        self.list_after(pane, to);
        self.stop_culling_outside(pane);
        self.start_culling_inside(pane);
        let is_exiting = self.panes[to].is_exiting;
        if self.panes[pane].is_exiting != is_exiting {
            self.set_exiting(scene, pane, is_exiting);
        }
        self.place_all_in(pane);
    }

    // The panes are placed in this order, each after the one that it is in.
    fn list_after(&mut self, pane: usize, to: usize) {
        let order = &self.panes.order;
        let place = |wanted: usize| order.iter().position(|listed| *listed == wanted);
        if place(to) < place(pane) {
            return;
        }
        let all = std::mem::take(&mut self.panes.order);
        let is_inside = |inner: &usize| self.is_part_of(*inner, pane);
        let (inside, mut order): (Vec<_>, Vec<_>) = all.into_iter().partition(is_inside);
        order.extend(inside);
        self.panes.order = order;
    }

    fn stop_culling_outside(&mut self, pane: usize) {
        let around = self.panes[pane].parent;
        if self.panes[pane].node.is_some() || self.panes[around].culls || !self.panes[pane].culls {
            return;
        }
        self.panes[pane].culls = false;
        let items = std::mem::take(&mut self.panes[pane].culled_items);
        let items = items.into_iter().map(CulledItem::from);
        self.pending.unculled.extend(items);
        let inside = |inner: &usize| self.panes[*inner].parent == pane && *inner != pane;
        let inner: Vec<usize> = self.panes.order.iter().copied().filter(inside).collect();
        for inner in inner {
            self.place_again(inner);
            self.stop_culling_outside(inner);
        }
    }

    fn start_culling_inside(&mut self, pane: usize) {
        let around = self.panes[pane].parent;
        if self.panes[pane].node.is_some() || self.panes[pane].culls || !self.panes[around].culls {
            return;
        }
        let order = self.panes.order.iter().copied();
        let mut inner: Vec<usize> = order
            .filter(|inner| self.is_part_of(*inner, pane))
            .collect();
        inner.retain(|inner| {
            let around = self.panes[*inner].parent;
            let starts = self.panes[*inner].node.is_none() && self.panes[around].culls;
            self.panes[*inner].culls |= starts;
            starts
        });
        for inner in &inner {
            self.place_again(*inner);
        }
        let texts = (0..self.labels.spots.len()).map(CulledItem::Text);
        let images = (0..self.nodes.count).map(CulledItem::Image);
        for item in texts.chain(images) {
            if let Some(own) = self.pane_with(item).filter(|own| inner.contains(own)) {
                self.track_item(own, item);
            }
        }
    }
}

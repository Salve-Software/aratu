//! Elements changed by hand that float from some moment on, or no more, and what is put in those
//! that do.

use aratu_scene::Scene;

use super::{Extent, Float, Place};
use crate::element::content::{Content, Paints};
use crate::host::Host;
use crate::host::pane_order::before::Onto;
use crate::host::panes::Seal;

impl Host {
    fn is_picture(&self, node: usize) -> bool {
        self.pictures.of_node.get(node).is_some() || self.drafts.is_picture(node)
    }

    // What is in a picture floats too, since a layer paints its boxes under its pictures.
    pub(crate) fn floats_by_hand(&self, node: usize) -> bool {
        if self.masks.holds(node) {
            return false;
        }
        let parent = self.nodes.tree.parent(node);
        let is_over = self.nodes.tree.may_cover(node) || self.drafts.is_raised(node);
        let is_in_picture = parent.is_some_and(|parent| self.is_picture(parent));
        is_in_picture || is_over && !self.is_over_app(node)
    }

    pub(crate) fn draft_content(&mut self, root: usize) -> Content {
        let (mut all, mut pending) = (Content::default(), vec![(root, false)]);
        while let Some((node, is_in_float)) = pending.pop() {
            if self.drafts.has_covers(node) {
                self.raise_relative_children(node);
            }
            let floats = if self.drafts.is_by_hand(node) || self.drafts.is_raised(node) {
                self.floats_by_hand(node)
            } else {
                self.drafts.floats(node)
            };
            let is_text = self.labels.of_node.get(node).is_some();
            let content = self.drafts.content(node, is_text);
            all.has_layers |= self.masks.holds(node);
            let is_apart = is_in_float || node != root && floats;
            if is_apart {
                all.moves |= content.moves;
            } else {
                all.add(content);
            }
            let children = self.nodes.tree.children(node);
            pending.extend(children.map(|child| (child, is_apart)));
        }
        all
    }

    fn float_that_shares(&self, node: usize) -> Option<usize> {
        if self.floats.is_empty() {
            return None;
        }
        let is_apart = |node: &usize| {
            self.floats.holds(*node)
                || self.panes.moved.get(*node).is_some()
                || self.panes.of_node.get(*node).is_some()
        };
        let float = self.ancestors(Some(node)).find(is_apart);
        float.filter(|float| self.floats.shares_a_layer(*float))
    }

    pub(crate) fn paint_in_float(&mut self, node: usize, paints: Paints) {
        if let Some(float) = self.float_that_shares(node) {
            self.floats.paint_too(float, paints);
        }
    }

    // An element that shares a layer with others has one of its own once there are layers in it.
    pub(crate) fn make_room_in_float(&mut self, scene: &mut Scene, node: usize) {
        if let Some(float) = self.float_that_shares(node) {
            self.give_pane_to_float(scene, float);
        }
    }

    pub(crate) fn moves_in_float(&mut self, node: usize) {
        if self.floats.is_empty() {
            return;
        }
        let mut next = Some(node);
        while let Some(node) = next {
            next = self.nodes.tree.parent(node);
            if self.nodes.noted[node]
                && let Some(float) = self.floats.by_node.get_mut(&node)
                && matches!(float.place, Place::Pane(_))
                && !std::mem::replace(&mut float.moves, true)
            {
                self.floats.note_change(node);
            }
        }
    }

    pub(crate) fn float_or_not(&mut self, scene: &mut Scene, node: usize) {
        let (floats, parent) = (self.floats_by_hand(node), self.nodes.tree.parent(node));
        let Some(parent) = parent.filter(|_| self.floats.holds(node) != floats) else {
            return;
        };
        if !floats {
            self.floats.note_change(node);
            self.floats.remove(node);
            self.make_room_in_float(scene, parent);
            self.moves_in_float(parent);
            let around = self.pane_inside(parent);
            return self.carry_back(scene, node, around);
        }
        let around = self.pane_inside(parent);
        let own = self.give_pane_to_float(scene, node);
        let overlay = self.overlay_pane(scene, around);
        self.adopt_pane(scene, own, &mut Onto::top_of(overlay));
        self.panes[overlay].seal = Seal::Open;
        let float = Float {
            overlay,
            place: Place::Pane(own),
            paints: Paints::Mixed,
            moves: true,
            extent: Extent::Unknown,
            rank: usize::MAX,
            listed_at: 0,
        };
        self.floats.insert(node, float);
        self.floats.note_change(node);
        self.nodes.noted[node] = true;
    }

    pub(crate) fn carry_float(&mut self, scene: &mut Scene, node: usize, to: usize) {
        let Some(mut float) = self.floats.by_node.get(&node).copied() else {
            return;
        };
        self.floats.note_change(node);
        self.floats.remove(node);
        let overlay = self.overlay_pane(scene, to);
        if let Place::Pane(own) = float.place {
            self.touch(node);
            self.adopt_pane(scene, own, &mut Onto::top_of(overlay));
        } else {
            self.panes[overlay].seal = Seal::Open;
            let first = self.first_layer(scene, overlay);
            let shared = self.panes[overlay].layers.last().unwrap_or(first);
            self.carry_inside(scene, node, &mut Onto::top_of(overlay));
            float.place = Place::Layer(shared);
        }
        self.panes[overlay].seal = Seal::Open;
        float.overlay = overlay;
        self.floats.insert(node, float);
        self.floats.note_change(node);
    }
}

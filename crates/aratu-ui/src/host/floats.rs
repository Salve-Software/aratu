//! The elements that may cover others, as absolute ones do. They share a layer until one of them
//! covers another: then each level of the pile has a layer.

mod by_hand;
mod levels;
mod relative;

use aratu_scene::{LayerId, Rect, Scene};
use rustc_hash::{FxHashMap, FxHashSet};

use super::Host;
use super::by_node::take_of;
use super::panes::Seal;
use crate::element::content::{Content, Paints};
use levels::{Floating, levels, overlapping};

#[derive(Clone, Copy)]
enum Place {
    Layer(LayerId),
    Scattered,
    Pane(usize),
}

// How far all in a float reached when it was last piled.
#[derive(Clone, Copy, PartialEq)]
enum Extent {
    Unknown,
    Anywhere,
    Within(Option<Rect>),
}

#[derive(Clone, Copy)]
struct Float {
    overlay: usize,
    place: Place,
    paints: Paints,
    moves: bool,
    extent: Extent,
    rank: usize,
    listed_at: usize,
}

#[derive(Default)]
pub(super) struct Floats {
    by_node: FxHashMap<usize, Float>,
    by_overlay: FxHashMap<usize, Vec<usize>>,
    placed: Vec<usize>,
    changed: Vec<usize>,
}

impl Floats {
    fn insert(&mut self, node: usize, mut float: Float) {
        let listed = self.by_overlay.entry(float.overlay).or_default();
        float.listed_at = listed.len();
        listed.push(node);
        self.by_node.insert(node, float);
    }

    pub(super) fn remove(&mut self, node: usize) {
        let Some(float) = take_of(&mut self.by_node, node) else {
            return;
        };
        let Some(listed) = self.by_overlay.get_mut(&float.overlay) else {
            return;
        };
        listed.swap_remove(float.listed_at);
        if let Some(moved) = listed.get(float.listed_at) {
            if let Some(moved) = self.by_node.get_mut(moved) {
                moved.listed_at = float.listed_at;
            }
        } else if listed.is_empty() {
            self.by_overlay.remove(&float.overlay);
        }
    }

    pub(super) fn note_change(&mut self, node: usize) {
        if let Some(float) = self.by_node.get(&node) {
            self.note_change_in(float.overlay);
        }
    }

    // One that moves may be over or under any other already.
    pub(super) fn note_placed(&mut self, node: usize) {
        let float = self.by_node.get(&node);
        if float.is_some_and(|float| float.extent != Extent::Anywhere) {
            self.placed.push(node);
        }
    }

    pub(super) fn note_change_in(&mut self, overlay: usize) {
        if self.changed.last() != Some(&overlay) {
            self.changed.push(overlay);
        }
    }

    pub(super) fn forget_changes_past(&mut self, panes: usize) {
        self.changed.retain(|overlay| *overlay < panes);
    }
}

impl Floats {
    pub(super) fn is_empty(&self) -> bool {
        self.by_node.is_empty()
    }

    pub(super) fn holds(&self, node: usize) -> bool {
        self.overlay_of(node).is_some()
    }

    pub(super) fn overlay_of(&self, node: usize) -> Option<usize> {
        if self.is_empty() {
            return None;
        }
        self.by_node.get(&node).map(|float| float.overlay)
    }

    pub(super) fn shares_a_layer(&self, node: usize) -> bool {
        let float = self.by_node.get(&node);
        float.is_some_and(|float| !matches!(float.place, Place::Pane(_)))
    }

    fn has_pane(&self, node: usize) -> bool {
        let float = self.by_node.get(&node);
        float.is_some_and(|float| matches!(float.place, Place::Pane(_)))
    }

    // What is painted in it later may go to a layer of another float, until all are piled again.
    pub(super) fn paint_too(&mut self, node: usize, paints: Paints) {
        if let Some(float) = self.by_node.get_mut(&node) {
            float.paints = float.paints.with(paints);
            float.place = Place::Scattered;
            self.note_change(node);
        }
    }

    pub(super) fn give_pane(&mut self, node: usize, pane: usize) {
        if let Some(float) = self.by_node.get_mut(&node) {
            (float.place, float.moves) = (Place::Pane(pane), true);
            self.note_change(node);
        }
    }
}

impl Host {
    pub(super) fn comes_back_with_layers(&self, node: usize) -> bool {
        self.floats.has_pane(node) && !self.nodes.tree.style(node).absolute
    }

    pub(super) fn add_float(
        &mut self,
        scene: &mut Scene,
        node: usize,
        [overlay, mut pane]: [usize; 2],
        content: Content,
    ) -> usize {
        if pane == overlay && content.has_layers {
            pane = self.open_pane_of(scene, node, overlay);
            self.panes[pane].is_only_to_float = true;
        }
        self.panes[overlay].seal = Seal::Open;
        let shared = (pane == overlay).then(|| {
            let first = self.first_layer(scene, overlay);
            self.panes[overlay].layers.last().unwrap_or(first)
        });
        let float = Float {
            overlay,
            place: shared.map_or(Place::Pane(pane), Place::Layer),
            paints: content.paints,
            moves: content.moves && shared.is_none(),
            extent: Extent::Unknown,
            rank: usize::MAX,
            listed_at: 0,
        };
        self.floats.insert(node, float);
        self.nodes.noted[node] = true;
        pane
    }

    pub(super) fn pile_floats(&mut self, scene: &mut Scene) {
        let mut placed = std::mem::take(&mut self.floats.placed);
        for node in placed.drain(..) {
            let among_others = self.outward_to_others(node);
            if let Some(node) = among_others.filter(|node| self.reaches_elsewhere(*node)) {
                self.floats.note_change(node);
            }
        }
        self.floats.placed = placed;
        let mut changed = std::mem::take(&mut self.floats.changed);
        let mut at = 0;
        while let Some(overlay) = changed.get(at) {
            let holder = self.float_that_holds(*overlay);
            let holder = holder.filter(|holder| self.reaches_elsewhere(*holder));
            changed.extend(holder.map(|holder| self.floats.by_node[&holder].overlay));
            at += 1;
        }
        changed.sort_unstable();
        changed.dedup();
        for overlay in changed.drain(..) {
            if !self.edits.aside.is_pane(self.panes[overlay].parent) {
                self.pile_overlay(scene, overlay);
            }
        }
        self.floats.changed = changed;
    }

    fn reaches_elsewhere(&self, node: usize) -> bool {
        let float = self.floats.by_node.get(&node);
        float.is_some_and(|float| match float.extent {
            Extent::Unknown => true,
            Extent::Anywhere => false,
            Extent::Within(area) => self.extent_of_all_in(node, &mut Vec::new()) != area,
        })
    }

    // One that is alone in its overlay covers nothing there, but the one that holds it may reach
    // further with it.
    fn outward_to_others(&self, node: usize) -> Option<usize> {
        let mut at = node;
        loop {
            let overlay = self.floats.by_node.get(&at)?.overlay;
            if self.floats.by_overlay[&overlay].len() > 1 {
                return Some(at);
            }
            at = self.float_that_holds(overlay)?;
        }
    }

    fn float_that_holds(&self, inner: usize) -> Option<usize> {
        let mut pane = self.panes[inner].parent;
        while pane != 0 && self.panes[pane].node.is_none() {
            let carried = self.panes[pane].carried;
            if let Some(node) = carried.filter(|node| self.floats.by_node.contains_key(node)) {
                return Some(node);
            }
            pane = self.panes[pane].parent;
        }
        None
    }

    fn pile_overlay(&mut self, scene: &mut Scene, overlay: usize) {
        let nodes = self.floats.by_overlay.get(&overlay);
        let Some(nodes) = nodes.filter(|nodes| nodes.len() > 1).cloned() else {
            return;
        };
        let (mut areas, mut pending) = (Vec::with_capacity(nodes.len()), Vec::new());
        let mut some_move = false;
        for node in nodes {
            let extent = if self.floats.by_node[&node].moves {
                some_move = true;
                Extent::Anywhere
            } else {
                let area = self.extent_of_all_in(node, &mut pending);
                areas.extend(area.map(|area| (area, node)));
                Extent::Within(area)
            };
            if let Some(float) = self.floats.by_node.get_mut(&node) {
                float.extent = extent;
            }
        }
        let mut pairs = overlapping(&mut areas);
        if pairs.is_empty() && !some_move {
            return;
        }
        let nodes = self.rank_floats(overlay);
        for node in pairs.as_flattened_mut() {
            *node = self.floats.by_node[node].rank;
        }
        let floating = nodes
            .iter()
            .map(|node| self.floats.by_node[node].floating());
        let levels = levels(&floating.collect::<Vec<_>>(), pairs);
        self.arrange_floats(scene, overlay, &nodes, &levels);
    }

    pub(super) fn extent_of_all_in(&self, root: usize, pending: &mut Vec<usize>) -> Option<Rect> {
        let has_pane = self.panes.moved.get(root).is_some();
        let mut extent: Option<Rect> = None;
        pending.push(root);
        while let Some(node) = pending.pop() {
            if !has_pane && node != root && self.is_float(node) {
                continue;
            }
            let words = self
                .labels
                .of_node
                .get(node)
                .map(|label| self.labels.spots[label].bounds);
            for frame in words.into_iter().chain([self.nodes.frames[node]]) {
                if frame.w > 0.0 && frame.h > 0.0 {
                    extent = Some(extent.map_or(frame, |extent| extent.union(frame)));
                }
            }
            let scrolls = |pane: usize| self.panes[pane].node.is_some();
            if !self.panes.of_node.get(node).is_some_and(scrolls) {
                pending.extend(self.nodes.tree.children(node));
            }
        }
        extent
    }

    fn rank_floats(&mut self, overlay: usize) -> Vec<usize> {
        let mut ranked = Vec::new();
        let root = self.content_node(self.panes[overlay].parent);
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            if self.nodes.noted[node] {
                let float = self.floats.by_node.get(&node);
                ranked.extend(float.filter(|float| float.overlay == overlay).map(|_| node));
            }
            if node == root || !self.panes.has_corner(node) {
                let first = pending.len();
                pending.extend(self.nodes.tree.children(node));
                pending[first..].reverse();
            }
        }
        self.rank_leaving(overlay, &mut ranked);
        for (rank, node) in ranked.iter().enumerate() {
            if let Some(float) = self.floats.by_node.get_mut(node) {
                float.rank = rank;
            }
        }
        ranked
    }

    fn rank_leaving(&self, overlay: usize, ranked: &mut Vec<usize>) {
        let nodes = &self.floats.by_overlay[&overlay];
        if ranked.len() == nodes.len() {
            return;
        }
        let staying: FxHashSet<usize> = ranked.iter().copied().collect();
        let rank = |node: &usize| self.floats.by_node[node].rank;
        for node in nodes.iter().filter(|node| !staying.contains(node)) {
            let under = ranked.iter().rposition(|other| rank(other) < rank(node));
            ranked.insert(under.map_or(0, |under| under + 1), *node);
        }
    }

    fn is_float(&self, node: usize) -> bool {
        self.nodes.noted[node] && self.floats.by_node.contains_key(&node)
    }

    fn arrange_floats(
        &mut self,
        scene: &mut Scene,
        overlay: usize,
        nodes: &[usize],
        levels: &[usize],
    ) {
        for node in nodes {
            if let Place::Pane(pane) = self.floats.by_node[node].place {
                self.first_layer(scene, pane);
            }
        }
        let mut inside = self.layers_by_pane(scene, overlay);
        let (mut arranged, mut left) = (Vec::new(), Vec::new());
        let mut own_layers = 0;
        let highest = levels.iter().copied().max().unwrap_or(0);
        for level in 0..=highest {
            let at_level = nodes.iter().zip(levels).filter(|(_, at)| **at == level);
            let at_level: Vec<_> = at_level
                .map(|(node, _)| (*node, self.floats.by_node[node].place))
                .collect();
            let mut shared = None;
            for (node, place) in &at_level {
                if matches!(place, Place::Pane(_)) {
                    continue;
                }
                let to = *shared.get_or_insert_with(|| {
                    own_layers += 1;
                    self.overlay_layer(scene, overlay, own_layers - 1)
                });
                if !matches!(place, Place::Layer(from) if *from == to) {
                    self.move_float(scene, *node, to, &mut left);
                }
            }
            arranged.extend(shared.map(|layer| vec![layer]));
            for (_, place) in &at_level {
                if let Place::Pane(pane) = place {
                    arranged.extend(inside.remove(pane));
                }
            }
        }
        self.arrange_layers(scene, overlay, &arranged);
        for layer in left {
            self.leave_layer(scene, layer);
        }
        self.panes[overlay].seal = Seal::Open;
    }

    fn move_float(&mut self, scene: &mut Scene, root: usize, to: LayerId, left: &mut Vec<LayerId>) {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            if node != root && self.is_float(node) {
                continue;
            }
            let first = pending.len();
            pending.extend(self.nodes.tree.children(node));
            pending[first..].reverse();
            let from = [
                self.move_box(scene, node, to),
                self.move_picture(scene, node, to),
                self.move_label(scene, node, to),
            ];
            for from in from.into_iter().flatten() {
                self.panes.painted[to.index()] += 1;
                left.push(from);
            }
        }
        if let Some(float) = self.floats.by_node.get_mut(&root) {
            float.place = Place::Layer(to);
        }
    }
}

impl Float {
    fn floating(&self) -> Floating {
        match self.place {
            Place::Layer(_) | Place::Scattered => Floating::InLayer(self.paints),
            Place::Pane(_) => Floating::InPane { moves: self.moves },
        }
    }
}

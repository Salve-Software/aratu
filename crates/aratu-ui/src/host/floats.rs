//! The elements that may cover others, as absolute ones do. They share a layer until one of them
//! covers another: then each level of the pile has a layer.

mod levels;

use aratu_scene::{LayerId, Rect, Scene};
use rustc_hash::{FxHashMap, FxHashSet};

use super::Host;
use super::panes::Seal;
use crate::element::content::{Content, Paints};
use levels::{Floating, levels, overlapping};

#[derive(Clone, Copy)]
enum Place {
    Layer(LayerId),
    Pane(usize),
}

struct Float {
    overlay: usize,
    place: Place,
    paints: Paints,
    moves: bool,
    rank: usize,
    listed_at: usize,
}

#[derive(Default)]
pub(super) struct Floats {
    by_node: FxHashMap<usize, Float>,
    by_overlay: FxHashMap<usize, Vec<usize>>,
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
        let Some(float) = self.by_node.remove(&node) else {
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

    pub(super) fn note_change_in(&mut self, overlay: usize) {
        if self.changed.last() != Some(&overlay) {
            self.changed.push(overlay);
        }
    }
}

impl Host {
    pub(super) fn add_float(
        &mut self,
        scene: &mut Scene,
        node: usize,
        [overlay, mut pane]: [usize; 2],
        content: Content,
    ) -> usize {
        if pane == overlay && content.has_layers {
            pane = self.open_pane(scene, None, overlay);
            self.panes.moved[node] = Some(pane);
            self.panes[pane].carried = Some(node);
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
            moves: content.moves,
            rank: usize::MAX,
            listed_at: 0,
        };
        self.floats.insert(node, float);
        self.nodes.noted[node] = true;
        pane
    }

    pub(super) fn pile_floats(&mut self, scene: &mut Scene) {
        let mut changed = std::mem::take(&mut self.floats.changed);
        let mut at = 0;
        while let Some(overlay) = changed.get(at) {
            changed.extend(self.overlay_that_holds(*overlay));
            at += 1;
        }
        changed.sort_unstable();
        changed.dedup();
        for overlay in changed.drain(..) {
            self.pile_overlay(scene, overlay);
        }
        self.floats.changed = changed;
    }

    fn overlay_that_holds(&self, inner: usize) -> Option<usize> {
        let mut pane = self.panes[inner].parent;
        while pane != 0 && self.panes[pane].node.is_none() {
            let carried = self.panes[pane].carried;
            if let Some(float) = carried.and_then(|node| self.floats.by_node.get(&node)) {
                return Some(float.overlay);
            }
            pane = self.panes[pane].parent;
        }
        None
    }

    fn pile_overlay(&mut self, scene: &mut Scene, overlay: usize) {
        let nodes = self.floats.by_overlay.get(&overlay);
        let Some(nodes) = nodes.filter(|nodes| nodes.len() > 1) else {
            return;
        };
        let (mut areas, mut pending) = (Vec::with_capacity(nodes.len()), Vec::new());
        let mut some_move = false;
        for node in nodes {
            if self.floats.by_node[node].moves {
                some_move = true;
            } else if let Some(area) = self.float_extent(*node, &mut pending) {
                areas.push((area, *node));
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

    fn float_extent(&self, float: usize, pending: &mut Vec<usize>) -> Option<Rect> {
        let has_pane = self.panes.moved[float].is_some();
        let mut extent: Option<Rect> = None;
        pending.push(float);
        while let Some(node) = pending.pop() {
            if !has_pane && node != float && self.is_float(node) {
                continue;
            }
            let frame = self.nodes.frames[node];
            if frame.w > 0.0 && frame.h > 0.0 {
                extent = Some(extent.map_or(frame, |extent| extent.union(frame)));
            }
            let scrolls = |pane: usize| self.panes[pane].node.is_some();
            if !self.panes.of_node[node].is_some_and(scrolls) {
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
            if node == root || !self.has_own_floats(node) {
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

    fn has_own_floats(&self, node: usize) -> bool {
        let scrolls = |pane: usize| self.panes[pane].node.is_some();
        self.panes.moved[node].is_some() || self.panes.of_node[node].is_some_and(scrolls)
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
                if let Place::Layer(from) = place {
                    let to = *shared.get_or_insert_with(|| {
                        own_layers += 1;
                        self.overlay_layer(scene, overlay, own_layers - 1)
                    });
                    if *from != to {
                        self.move_float(scene, *node, to, &mut left);
                    }
                }
            }
            arranged.extend(shared);
            for (_, place) in &at_level {
                if let Place::Pane(pane) = place {
                    arranged.extend(inside.remove(pane).unwrap_or_default());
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
            Place::Layer(_) => Floating::InLayer(self.paints),
            Place::Pane(_) => Floating::InPane { moves: self.moves },
        }
    }
}

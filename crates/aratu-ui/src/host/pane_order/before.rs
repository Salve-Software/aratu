//! Where an element goes in the flow of its pane: right over what comes before it in the tree.

use aratu_scene::{LayerId, Scene};
use smallvec::{SmallVec, smallvec};

use super::Host;

// Over all in a pane. Or right over a layer, and what waits there up to a pane, and then over what was
// put last, in a layer of its own if something that floats now comes back between the two.
pub(crate) struct Onto {
    pub(crate) pane: usize,
    pub(crate) over: Option<LayerId>,
    pub(crate) past: Option<usize>,
    pub(crate) is_apart: bool,
}

impl Onto {
    pub(crate) fn top_of(pane: usize) -> Self {
        Self {
            pane,
            over: None,
            past: None,
            is_apart: false,
        }
    }
}

impl Host {
    pub(crate) fn place_in_flow(&mut self, scene: &mut Scene, node: usize, pane: usize) -> Onto {
        let mut onto = Onto::top_of(pane);
        let before = self.layer_before(scene, node, &mut onto);
        onto.over = Some(before.unwrap_or_else(|| self.first_layer(scene, pane)));
        onto
    }

    fn layer_before(&self, scene: &Scene, node: usize, onto: &mut Onto) -> Option<LayerId> {
        let mut at = node;
        loop {
            let parent = self.nodes.tree.parent(at)?;
            let before = |child: &usize| self.nodes.tree.previous_sibling(*child);
            let mut before = std::iter::successors(before(&at), before);
            let last = before.find_map(|child| self.last_layer_in(scene, child, onto));
            if last.is_some() || self.panes.of_node.get(parent).is_some() {
                return last;
            }
            let own = self.last_own_layer(parent);
            let pane = self.panes.moved.get(parent).or(self.masks.pane_of(parent));
            if own.is_some() || pane.is_some() || self.floats.holds(parent) {
                return own;
            }
            at = parent;
        }
    }

    pub(crate) fn top_of_all_in(&self, scene: &Scene, pane: usize) -> Option<LayerId> {
        let mut from_above = scene.order().iter().copied().rev();
        from_above.find(|layer| self.is_of_part(*layer, pane))
    }

    fn last_layer_in(&self, scene: &Scene, root: usize, onto: &mut Onto) -> Option<LayerId> {
        let mut pending: SmallVec<[(usize, bool); 8]> = smallvec![(root, false)];
        while let Some((node, are_children_done)) = pending.pop() {
            if are_children_done {
                if let Some(own) = self.last_own_layer(node) {
                    return Some(own);
                }
                continue;
            }
            if self.floats.holds(node) {
                onto.is_apart |= self.comes_back_with_layers(node);
                continue;
            }
            if self.masks.holds(node) || self.drafts.is_waiting(node) {
                continue;
            }
            let panes = [self.panes.moved.get(node), self.panes.of_node.get(node)];
            for pane in panes.into_iter().flatten() {
                if let Some(top) = self.top_of_all_in(scene, pane) {
                    return Some(top);
                }
                onto.past.get_or_insert(pane);
            }
            pending.push((node, true));
            pending.extend(self.nodes.tree.children(node).map(|child| (child, false)));
        }
        None
    }

    fn last_own_layer(&self, node: usize) -> Option<LayerId> {
        let label = self.labels.of_node.get(node);
        let place = label.and_then(|label| self.labels.spots[label].place.as_ref());
        let words = place.map(|place| place.layer);
        let over_box = words.or_else(|| self.native_views.layer_of(node));
        let over_box = over_box.or_else(|| self.layer_of_image(node));
        over_box.or_else(|| self.layer_of_quads(node))
    }
}

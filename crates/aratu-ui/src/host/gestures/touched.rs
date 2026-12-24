//! What is under a finger: a box, or a scroll element, which is touched also where it draws nothing.

use aratu_scene::{LayerId, Scene};

use crate::host::Host;

impl Host {
    pub(crate) fn node_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let hit = scene.hit_test(x, y);
        let is_over_hit = |layer: &&LayerId| hit.is_none_or(|hit| hit.layer != **layer);
        let mut over_hit = scene.order().iter().rev().take_while(is_over_hit);
        let scroller = over_hit.find_map(|layer| self.scroller_from(scene, *layer, [x, y]));
        scroller.or_else(|| {
            let hit = hit?;
            self.boxes.by_quad.get(&(hit.layer, hit.quad)).copied()
        })
    }

    pub(crate) fn pane_around(&self, hit: Option<usize>) -> Option<usize> {
        let mut panes = self
            .ancestors(hit)
            .filter_map(|node| self.panes.of_node[node]);
        panes.find(|pane| self.takes_drags(*pane))
    }

    fn scroller_from(&self, scene: &Scene, layer: LayerId, [x, y]: [f32; 2]) -> Option<usize> {
        let pane = &self.panes[self.panes.of_layer.get(layer)?];
        let is_there = pane.clip.is_some_and(|clip| clip.contains(x, y));
        let is_seen = pane.total_opacity > 0.0 && scene[layer].hit_testable();
        let is_lowest = pane.layers.first == Some(layer);
        let is_touched = is_there && is_seen && is_lowest && !pane.only_clips;
        pane.node.filter(|_| is_touched)
    }
}

//! What is under a finger: a box, or a scroll element, which is touched also where it draws nothing.

use aratu_scene::{Hit, HitArea, LayerId, Scene};

use crate::clock;
use crate::host::Host;

/// What a finger finds in an element and in all that is inside of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HitTest {
    #[default]
    Boxes,
    Listeners,
    Nothing,
}

impl Host {
    pub(crate) fn node_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let hit = self.hit_at(scene, x, y);
        let is_over_hit = |layer: &&LayerId| hit.is_none_or(|hit| hit.layer != **layer);
        let mut over_hit = scene.order().iter().rev().take_while(is_over_hit);
        let scroller = over_hit.find_map(|layer| self.scroller_from(scene, *layer, [x, y]));
        scroller.or_else(|| {
            let hit = hit?;
            self.boxes.by_quad.get((hit.layer, hit.quad))
        })
    }

    fn finds_every_box(&self) -> bool {
        let mut asked = self.handlers.hit_tests.values();
        asked.all(|finds| *finds == HitTest::Boxes)
    }

    pub(crate) fn hit_at(&self, scene: &Scene, x: f32, y: f32) -> Option<Hit> {
        let now = clock::now();
        if self.finds_every_box() {
            return scene.hit_test_where([x, y], now, |_| true);
        }
        scene.hit_test_where([x, y], now, |hit| self.is_hit_found(hit))
    }

    pub(crate) fn hit_area(&self, scene: &Scene, of: Hit) -> Option<HitArea> {
        let now = clock::now();
        if self.finds_every_box() {
            return scene.hit_area_where(of, now, |_| true);
        }
        let is_found = self.is_hit_found(of);
        is_found.then(|| scene.hit_area_where(of, now, |over| self.is_hit_found(over)))?
    }

    pub(crate) fn pane_around(&self, hit: Option<usize>) -> Option<usize> {
        let mut panes = self
            .ancestors(hit)
            .filter_map(|node| self.panes.of_node.get(node));
        panes.find(|pane| self.takes_drags(*pane))
    }

    pub(crate) fn set_hit_test(&mut self, node: usize, finds: HitTest) {
        self.handlers.hit_tests.insert(node, finds);
    }

    fn is_hit_found(&self, hit: Hit) -> bool {
        let node = self.boxes.by_quad.get((hit.layer, hit.quad));
        node.is_none_or(|node| self.is_found(node))
    }

    fn is_found(&self, node: usize) -> bool {
        let around = std::iter::successors(Some(node), |node| self.outward(*node));
        let asked = around.filter_map(|node| self.handlers.hit_tests.get(&node));
        let mut nearest = None;
        for finds in asked {
            if *finds == HitTest::Nothing {
                return false;
            }
            nearest = nearest.or(Some(*finds));
        }
        nearest != Some(HitTest::Listeners) || self.hears_fingers(node)
    }

    fn hears_fingers(&self, node: usize) -> bool {
        self.handlers.hear_fingers(node)
            || self.fields.by_node.contains_key(&node)
            || self.native_views.number(node).is_some()
            || self.panes.of_node.get(node).is_some()
    }

    fn scroller_from(&self, scene: &Scene, layer: LayerId, [x, y]: [f32; 2]) -> Option<usize> {
        let pane = &self.panes[self.panes.of_layer.get(layer)?];
        let node = pane.node.filter(|_| !pane.only_clips)?;
        let is_lowest = pane.layers.first == Some(layer);
        let is_seen = pane.place.opacity > 0.0 && scene[layer].hit_testable();
        let is_there = || pane.place.clip.is_some_and(|clip| clip.contains(x, y));
        let is_masked = || scene.is_hidden_by_its_mask(layer, clock::now());
        let takes_touches = is_lowest && is_seen && is_there() && !is_masked();
        (takes_touches && self.is_found(node)).then_some(node)
    }
}

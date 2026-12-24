//! The box of an element that is changed by hand, also when the element had none.

use aratu_scene::{LayerId, QuadStyle, Scene};

use crate::element::content::Content;
use crate::host::Host;
use crate::host::nodes::NodeRef;

impl Host {
    pub(super) fn paint(&mut self, target: NodeRef, change: impl FnOnce(QuadStyle) -> QuadStyle) {
        let Some(node) = self.live(target) else {
            return;
        };
        let before = self.boxes.styles[node];
        let style = change(before);
        self.boxes.styles[node] = style;
        let is_seen = style.fill.0[3] > 0 || style.border_width() > 0.0;
        if self.drafts.is_waiting(node) {
            return self.drafts.give_box(node, is_seen);
        }
        if style == before {
            return;
        }
        if self.boxes.quads[node].is_some() {
            self.boxes.changed_styles.push(node);
        } else if is_seen {
            self.edits.unboxed.push(target);
        }
        if self.pictures.of_node[node].is_some() {
            self.pictures.changed.push(node);
        }
        if self.nodes.noted[node] {
            self.boxes.changed_decorations.push(node);
        }
    }

    fn layer_around(&self, node: usize, pane: usize) -> Option<LayerId> {
        let outer = self.nodes.tree.parent(node);
        let around = self.ancestors(outer.filter(|_| self.panes.moved[node].is_none()));
        let mut around = around.take_while(|around| self.painted_in(*around) == pane);
        around.find_map(|around| self.layer_of_quads(around))
    }

    pub(super) fn give_box(&mut self, scene: &mut Scene, node: usize) {
        if self.boxes.quads[node].is_some() {
            return;
        }
        self.paint_in_float(node, Content::of([true, false, false]).paints);
        let layer = if let Some(layer) = self.layer_of_quads(node) {
            self.add_box_in(scene, layer, node);
            self.move_box(scene, node, layer);
            layer
        } else {
            let pane = self.painted_in(node);
            let layer = match self.layer_around(node, pane) {
                Some(layer) => layer,
                None => self.lowest_layer(scene, pane),
            };
            self.panes.painted[layer.index()] += 1;
            self.add_box_in(scene, layer, node);
            layer
        };
        self.raise_inside(scene, node, layer);
        self.fields_changed();
        self.touch(node);
        self.pending.layout = true;
    }

    fn raise_inside(&mut self, scene: &mut Scene, root: usize, layer: LayerId) {
        let mut pending: Vec<usize> = self.nodes.tree.children(root).collect();
        while let Some(node) = pending.pop() {
            if self.panes.moved[node].is_some() {
                continue;
            }
            let around = self.quad_around(node, layer);
            let lowest = self.lowest_quad(node, layer);
            if lowest.zip(around).is_some_and(|(own, around)| own < around) {
                self.move_box(scene, node, layer);
            }
            if self.panes.of_node[node].is_none() {
                pending.extend(self.nodes.tree.children(node));
            }
        }
    }
}

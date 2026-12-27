//! The box of an element that is changed by hand, also when the element had none.

use aratu_scene::{LayerId, QuadKind, QuadStyle, Radii, Rgba, Scene};

use crate::element::content::Content;
use crate::host::Host;
use crate::host::nodes::NodeRef;

// The closest thing that an element is painted over, of what it is in.
#[derive(Clone, Copy)]
enum Around {
    Quads(LayerId),
    Material(LayerId),
}

impl Host {
    pub(super) fn fill(&mut self, node: usize, color: Rgba) {
        if self.shows_material(node) {
            return self.fill_behind_material(node, color);
        }
        let style = self.boxes.styles[node];
        if style.kind() == QuadKind::Box {
            return self.paint(node, |mut style| {
                style.fill = color;
                style
            });
        }
        let nothing = QuadStyle::fill(Rgba::TRANSPARENT);
        let line = self
            .outer_line(node)
            .map(|line| std::mem::replace(line, nothing));
        let line = line.unwrap_or(nothing);
        let plain = QuadStyle::fill(color).border(line.border_width(), line.border_color);
        let plain = plain.with_radii(style.radii());
        self.paint(node, |_| plain);
    }

    fn fill_behind_material(&mut self, node: usize, color: Rgba) {
        match self.edits.renewals.get_mut(&node) {
            Some(renewal) => renewal.set_ground(color),
            None if self.drafts.is_waiting(node) => self.drafts.set_ground(node, color),
            None => self.fill_material(node, color),
        }
    }

    fn shows_material(&self, node: usize) -> bool {
        match self.edits.renewals.get(&node) {
            Some(renewal) => renewal.is_material(),
            None if self.drafts.is_waiting(node) => self.drafts.is_material(node),
            None => self.native_views.is_material(node),
        }
    }

    pub(super) fn border(&mut self, node: usize, width: f32, color: Rgba) {
        let style = self.boxes.styles[node];
        if style.kind() == QuadKind::Box {
            return self.paint(node, |style| style.border(width, color));
        }
        let next = QuadStyle::fill(Rgba::TRANSPARENT).border(width, color);
        let next = next.with_radii(style.radii());
        if let Some(line) = self.outer_line(node) {
            *line = next;
        } else if self.drafts.is_waiting(node) {
            self.drafts.set_outer_line(node, next);
        } else {
            self.edits.lined.push((self.node_ref(node), next));
        }
        self.corners_or_border_changed(node);
    }

    pub(super) fn round(&mut self, node: usize, change: impl Fn(Radii) -> Radii) {
        self.paint(node, |style| style.with_radii(change(style.radii())));
        if let Some(line) = self.outer_line(node) {
            *line = line.with_radii(change(line.radii()));
        }
    }

    pub(super) fn tint(&mut self, target: NodeRef, color: Option<Rgba>) {
        let Some(node) = self.live(target) else {
            return;
        };
        match self.edits.renewals.get_mut(&node) {
            Some(renewal) => renewal.set_tint(color),
            None if self.drafts.is_waiting(node) => self.drafts.set_tint(node, color),
            None => self.set_tint(node, color),
        }
    }

    // The border of a gradient, which has none of its own.
    fn outer_line(&mut self, node: usize) -> Option<&mut QuadStyle> {
        if self.drafts.is_waiting(node) {
            return self.drafts.outer_line(node);
        }
        let mut lined = self.edits.lined.iter_mut();
        if let Some((_, line)) = lined.find(|(lined, _)| lined.node == node) {
            return Some(line);
        }
        if let Some(renewal) = self.edits.renewals.get_mut(&node) {
            return renewal.outer_line();
        }
        self.boxes.border_to_change(node)
    }

    pub(super) fn give_line(&mut self, scene: &mut Scene, node: usize, line: QuadStyle) {
        let layer = self.layer_of_quads(node);
        let Some(layer) = layer.filter(|_| line.border_width() > 0.0) else {
            return;
        };
        self.boxes.changed_decorations.push(node);
        self.nodes.noted[node] = true;
        if let Some(shown) = self.boxes.border_to_change(node) {
            *shown = line;
            return;
        }
        let quad = self.insert_quad(scene, layer, node, line);
        self.boxes.add_border(layer, node, (quad, line));
        self.move_box(scene, node, layer);
        self.raise_inside(scene, node, layer);
    }

    fn paint(&mut self, node: usize, change: impl FnOnce(QuadStyle) -> QuadStyle) {
        let before = self.boxes.styles[node];
        let style = change(before);
        self.boxes.styles[node] = style;
        let is_seen = style.fill.0[3] > 0 || style.border_width() > 0.0;
        if self.drafts.is_waiting(node) {
            return self.drafts.give_box(node, is_seen);
        }
        if let Some(renewal) = self.edits.renewals.get_mut(&node) {
            renewal.give_box(is_seen);
        }
        if style == before {
            return;
        }
        self.corners_or_border_changed(node);
        if self.boxes.quads[node].is_some() {
            self.boxes.changed_styles.push(node);
        } else if is_seen {
            self.edits.unboxed.push(self.node_ref(node));
        }
        if self.pictures.of_node.get(node).is_some() {
            self.pictures.changed.push(node);
        }
        if self.nodes.noted[node] {
            self.boxes.changed_decorations.push(node);
        }
    }

    fn layer_around(&self, node: usize, pane: usize) -> Option<Around> {
        let outer = self.nodes.tree.parent(node);
        let around = self.ancestors(outer.filter(|_| self.panes.moved.get(node).is_none()));
        let mut around = around.take_while(|around| self.painted_in(*around) == pane);
        let around = around.find_map(|around| {
            let material = self.native_views.layer_of_material(around);
            let quads = || self.layer_of_quads(around).map(Around::Quads);
            material.map(Around::Material).or_else(quads)
        });
        let stretched = self.panes[pane].stretched_layers();
        around.filter(|around| match around {
            Around::Quads(layer) => !stretched.contains(&Some(*layer)),
            Around::Material(_) => true,
        })
    }

    pub(super) fn layer_under_content(&mut self, scene: &mut Scene, node: usize) -> LayerId {
        if let Some(layer) = self.stretched_layer_of(node) {
            return layer;
        }
        let pane = self.painted_in(node);
        let own = self.layer_of_quads(node).map(Around::Quads);
        let layer = match own.or_else(|| self.layer_around(node, pane)) {
            Some(Around::Quads(layer)) => layer,
            Some(Around::Material(under)) => self.layer_right_over(scene, pane, under),
            None => self.lowest_layer(scene, pane),
        };
        self.panes.painted[layer.index()] += 1;
        layer
    }

    pub(super) fn layer_of_new_picture(&mut self, scene: &mut Scene, node: usize) -> LayerId {
        let own = self.panes.moved.get(node);
        let stretched = own.and_then(|own| self.panes[own].stretched_layers()[1]);
        stretched.unwrap_or_else(|| self.layer_under_content(scene, node))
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
            let layer = self.layer_under_content(scene, node);
            self.add_box_in(scene, layer, node);
            layer
        };
        self.raise_inside(scene, node, layer);
        self.fields_changed();
        self.touch(node);
        self.pending.layout = true;
    }

    pub(super) fn raise_inside(&mut self, scene: &mut Scene, root: usize, layer: LayerId) {
        self.raise_native_view(scene, root, layer);
        let mut pending: Vec<usize> = self.nodes.tree.children(root).collect();
        while let Some(node) = pending.pop() {
            if self.panes.moved.get(node).is_some() {
                continue;
            }
            let around = self.quad_around(node, layer);
            let lowest = self.lowest_quad(node, layer);
            if lowest.zip(around).is_some_and(|(own, around)| own < around) {
                self.move_box(scene, node, layer);
            }
            self.raise_native_view(scene, node, layer);
            if self.panes.of_node.get(node).is_none() {
                pending.extend(self.nodes.tree.children(node));
            }
        }
    }
}

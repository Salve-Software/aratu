//! The boxes of elements whose size is animated.

use aratu_scene::{Clip, LayerId, Placement, Rect, Scene};

use super::Host;
use super::flush::{intersection, snap};
use super::panes::Pane;

pub(super) struct BoxStretch {
    node: usize,
    pub(super) layer: LayerId,
    by: [f32; 2],
    drawn: [f32; 2],
    clip: Option<Clip>,
}

impl Pane {
    pub(super) fn stretched_layer(&self) -> Option<LayerId> {
        self.stretch.as_ref().map(|stretch| stretch.layer)
    }

    pub(super) fn box_placement(&self, corner: [f32; 2]) -> Option<(LayerId, Placement)> {
        let stretch = self.stretch.as_ref()?;
        let place = Placement {
            stretch: stretch.drawn,
            clip: stretch.clip,
            ..self.placement(corner)
        };
        Some((stretch.layer, place))
    }

    pub(super) fn layer_placements(
        &self,
        corner: [f32; 2],
    ) -> impl Iterator<Item = (LayerId, Placement)> + '_ {
        let place = self.placement(corner);
        let rest = self.layers.iter().map(move |layer| (layer, place));
        self.box_placement(corner).into_iter().chain(rest)
    }
}

impl Host {
    pub(super) fn has_box(&self, node: usize) -> bool {
        self.boxes.quads[node].is_some()
            || self.pictures.of_node[node].is_some()
            || self.boxes.decorations.contains_key(&node)
            || self.nodes.tree.children(node).next().is_some()
    }

    pub(super) fn stretched_layer_of(&self, node: usize) -> Option<LayerId> {
        self.panes[self.panes.moved[node]?].stretched_layer()
    }

    pub(super) fn set_layout_shift(&mut self, pane: usize, [x, y, w, h]: [f32; 4]) {
        let pane = &mut self.panes[pane];
        let shifted = std::mem::replace(&mut pane.layout_shift, [x, y]) != [x, y];
        let stretched = (pane.stretch.as_mut())
            .is_some_and(|stretch| std::mem::replace(&mut stretch.by, [w, h]) != [w, h]);
        self.pending.scroll |= shifted || stretched;
    }

    pub(super) fn set_closed(&mut self, pane: usize, part: f32) {
        self.pending.scroll |= self.panes[pane].closed != part;
        self.panes[pane].closed = part;
    }

    pub(super) fn separate_what_closes(&mut self, scene: &mut Scene, pane: usize) {
        let pane = &self.panes[pane];
        let node = pane.carried.filter(|_| pane.closed != 0.0);
        if let Some(node) = node.filter(|_| pane.stretch.is_none()) {
            self.separate_box(scene, node);
        }
    }

    pub(super) fn separate_box(&mut self, scene: &mut Scene, node: usize) {
        let Some(own) = self.panes.moved[node] else {
            return;
        };
        if self.panes[own].stretch.is_some() {
            return;
        }
        let lowest = self.lowest_layer(scene, own);
        let layer = scene.insert_layer_under(lowest);
        self.panes.of_layer.insert(layer, own);
        self.move_box(scene, node, layer);
        self.move_picture(scene, node, layer);
        self.panes[own].stretch = Some(Box::new(BoxStretch {
            node,
            layer,
            by: [0.0, 0.0],
            drawn: [0.0, 0.0],
            clip: None,
        }));
        self.pending.scroll = true;
    }

    pub(super) fn stretched_box(&self, node: usize, scale: f32) -> Rect {
        let own = self.panes.moved[node].and_then(|own| self.panes[own].stretch.as_ref());
        let [wider, taller] = own.map_or([0.0, 0.0], |stretch| stretch.drawn);
        let frame = snap(self.painted_frame(node), scale);
        Rect {
            w: (frame.w + wider).max(0.0),
            h: (frame.h + taller).max(0.0),
            ..frame
        }
    }

    pub(super) fn resolve_stretch(
        &mut self,
        index: usize,
        flown: [f32; 2],
        scale: f32,
        at_rest: bool,
    ) {
        let pane = &mut self.panes[index];
        let Some(stretch) = &mut pane.stretch else {
            return;
        };
        let node = stretch.node;
        let gone = self.nodes.frames[node].h * pane.closed;
        let [wider, taller] = [stretch.by[0] + flown[0], stretch.by[1] + flown[1] - gone];
        stretch.drawn = [wider, taller].map(|by| {
            if at_rest {
                (by * scale).round() / scale
            } else {
                by
            }
        });
        let ends = self.to_window_rect(index, self.stretched_box(node, scale));
        let (width, height, _) = self.view;
        let pane = &mut self.panes[index];
        let whole = pane.clip;
        let around = whole.map_or(Rect::new(0.0, 0.0, width, height), |clip| clip.rect);
        let mut cut = intersection(around, ends);
        if wider == 0.0 {
            (cut.x, cut.w) = (around.x, around.w);
        }
        if taller == 0.0 {
            (cut.y, cut.h) = (around.y, around.h);
        }
        let cut = Clip::from(cut);
        pane.clip = Some(whole.map_or(cut, |whole| cut.within(&whole)));
        if let Some(stretch) = &mut pane.stretch {
            stretch.clip = whole;
        }
    }
}

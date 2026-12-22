//! The boxes of elements whose size is animated.

use aratu_scene::{LayerId, Placement, QuadId, Rect, Scene};

use super::Host;
use super::flush::{intersection, snap};
use super::panes::Pane;

pub(super) struct BoxStretch {
    node: usize,
    pub(super) layer: LayerId,
    by: [f32; 2],
    drawn: [f32; 2],
    clip: Option<Rect>,
}

impl Pane {
    pub(super) fn box_placement(&self) -> Option<(LayerId, Placement)> {
        let stretch = self.stretch.as_ref()?;
        let place = Placement {
            stretch: stretch.drawn,
            clip: stretch.clip,
            ..self.placement()
        };
        Some((stretch.layer, place))
    }

    pub(super) fn layer_placements(&self) -> impl Iterator<Item = (LayerId, Placement)> + '_ {
        let place = self.placement();
        let rest = self.layers.iter().map(move |layer| (layer, place));
        self.box_placement().into_iter().chain(rest)
    }
}

impl Host {
    pub(super) fn has_box(&self, node: usize) -> bool {
        self.boxes.quads[node].is_some()
            || self.pictures.of_node[node].is_some()
            || self.boxes.decorations.contains_key(&node)
            || self.nodes.tree.children(node).next().is_some()
    }

    pub(super) fn set_stretch(&mut self, pane: usize, by: [f32; 2]) {
        if let Some(stretch) = &mut self.panes[pane].stretch
            && stretch.by != by
        {
            stretch.by = by;
            self.pending.scroll = true;
        }
    }

    pub(super) fn separate_box(&mut self, scene: &mut Scene, node: usize) {
        let Some(own) = self.panes.moved[node] else {
            return;
        };
        let pane = &self.panes[own];
        let Some(rest) = pane.layers.first.filter(|_| pane.stretch.is_none()) else {
            return;
        };
        let layer = scene.insert_layer_under(rest);
        self.panes.of_layer.insert(layer, own);
        let mut take = |from: LayerId, quad: QuadId| {
            let (rect, style) = scene[from].quads.remove(quad).unwrap_or_default();
            let taken = scene[layer].quads.insert(rect, style);
            if let Some(node) = self.boxes.by_quad.remove(&(from, quad)) {
                self.boxes.by_quad.insert((layer, taken), node);
            }
            taken
        };
        let mut trim = self.boxes.decorations.get_mut(&node);
        if let Some(trim) = trim.as_deref_mut()
            && let Some((shadow, _)) = &mut trim.shadow
        {
            *shadow = take(trim.layer, *shadow);
        }
        if let Some((from, quad)) = &mut self.boxes.quads[node] {
            (*from, *quad) = (layer, take(*from, *quad));
        }
        if let Some(trim) = trim {
            let from = std::mem::replace(&mut trim.layer, layer);
            for quad in trim.borders_mut() {
                *quad = take(from, *quad);
            }
        }
        self.reset_picture_layer(scene, node, layer);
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
        let frame = snap(self.nodes.frames[node], scale);
        Rect {
            w: (frame.w + wider).max(0.0),
            h: (frame.h + taller).max(0.0),
            ..frame
        }
    }

    pub(super) fn resolve_stretch(&mut self, index: usize, scale: f32, at_rest: bool) {
        let Some(stretch) = &mut self.panes[index].stretch else {
            return;
        };
        let ([wider, taller], node) = (stretch.by, stretch.node);
        stretch.drawn = stretch.by.map(|by| {
            if at_rest {
                (by * scale).round() / scale
            } else {
                by
            }
        });
        let ends = self.to_window_rect(index, self.stretched_box(node, scale));
        let (width, height, _) = self.view;
        let pane = &mut self.panes[index];
        let around = pane.clip.unwrap_or(Rect::new(0.0, 0.0, width, height));
        let mut cut = intersection(around, ends);
        if wider == 0.0 {
            (cut.x, cut.w) = (around.x, around.w);
        }
        if taller == 0.0 {
            (cut.y, cut.h) = (around.y, around.h);
        }
        let whole = pane.clip.replace(cut);
        if let Some(stretch) = &mut pane.stretch {
            stretch.clip = whole;
        }
    }
}

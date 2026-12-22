//! The boxes of elements that spring to the size layout gives them, from the one they had.

use aratu_scene::{LayerId, Placement, QuadId, Rect, Scene};

use super::Host;
use super::panes::Pane;
use super::placing::{intersection, snap};

/// What an element paints itself, in a layer under the rest of it: how much wider and taller than it
/// is it should be, how much it is drawn, and what cuts it, which is not what cuts the rest.
pub(super) struct Stretch {
    node: usize,
    pub(super) layer: LayerId,
    by: [f32; 2],
    drawn: [f32; 2],
    clip: Option<Rect>,
}

impl Pane {
    /// Where the box of an element that changes size goes, and in which layer.
    pub(super) fn stretched(&self) -> Option<(LayerId, Placement)> {
        let stretch = self.stretch.as_ref()?;
        let place = Placement {
            stretch: stretch.drawn,
            clip: stretch.clip,
            ..self.placement()
        };
        Some((stretch.layer, place))
    }

    /// The layers of the pane, each with where it goes.
    pub(super) fn placed(&self) -> impl Iterator<Item = (LayerId, Placement)> + '_ {
        let place = self.placement();
        let rest = self.layers.iter().map(move |layer| (layer, place));
        self.stretched().into_iter().chain(rest)
    }
}

impl Host {
    /// Whether an element has a box or something in it, which a text alone does not.
    pub(super) fn has_box(&self, node: usize) -> bool {
        self.boxes.quads[node].is_some()
            || self.pictures.of_node[node].is_some()
            || self.boxes.trims.contains_key(&node)
            || self.nodes.tree.children(node).next().is_some()
    }

    pub(super) fn set_stretch(&mut self, pane: usize, by: [f32; 2]) {
        if let Some(stretch) = &mut self.panes[pane].stretch
            && stretch.by != by
        {
            stretch.by = by;
            self.due.scroll = true;
        }
    }

    /// Takes what an element paints itself to a layer under the rest of it, the first time.
    pub(super) fn part_box(&mut self, scene: &mut Scene, node: usize) {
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
        let mut trim = self.boxes.trims.get_mut(&node);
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
            for quad in trim.lines_mut() {
                *quad = take(from, *quad);
            }
        }
        self.part_picture(scene, node, layer);
        self.panes[own].stretch = Some(Box::new(Stretch {
            node,
            layer,
            by: [0.0, 0.0],
            drawn: [0.0, 0.0],
            clip: None,
        }));
        self.due.scroll = true;
    }

    /// The box of a node as large as it is drawn now.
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

    /// Works out how large a pane's box is drawn, with its ends on whole pixels when `at_rest`, and
    /// cuts what is in it there, along the sides it is stretched by.
    pub(super) fn settle_stretch(&mut self, index: usize, scale: f32, at_rest: bool) {
        let Some(stretch) = &mut self.panes[index].stretch else {
            return;
        };
        let ([wider, taller], node) = (stretch.by, stretch.node);
        stretch.drawn = stretch.by.map(|by| match at_rest {
            true => (by * scale).round() / scale,
            false => by,
        });
        let ends = self.shown_rect(index, self.stretched_box(node, scale));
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

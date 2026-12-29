//! What is behind the letters of a text, as boxes of its layer under them. Letters that have some put these
//! functions there, so that an app without them does not have them.

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Scene};
use rustc_hash::FxHashMap;

use super::Host;
use super::boxes::paint_over;
use super::flush::snap_from;
use super::labels::{LabelPlace, Spot};

pub(crate) struct Grounds {
    pub(super) note: fn(&mut Host, usize),
    pub(super) place: fn(&mut Host, &mut Scene, usize, f32),
    pub(super) remove: fn(&mut Host, &mut Scene, usize, LayerId),
    pub(super) under: fn(&Host, usize) -> Option<QuadId>,
}

pub(crate) const GROUNDS: &Grounds = &Grounds {
    note: Host::note_grounds,
    place: Host::place_grounds,
    remove: Host::remove_grounds,
    under: Host::ground_under,
};

// Of a label, the node that it is of and what is painted behind its letters.
type QuadsOfLabels = FxHashMap<usize, (usize, Vec<QuadId>)>;

impl Host {
    fn ground_quads(&mut self) -> &mut QuadsOfLabels {
        let kept = self
            .labels
            .ground_quads
            .get_or_insert_with(|| Box::new(QuadsOfLabels::default()));
        kept.downcast_mut().expect("nothing else is put there")
    }

    fn note_grounds(&mut self, node: usize) {
        let label = self.label_of(node);
        if label.is_some_and(|label| label.paragraph.has_grounds())
            && let Some(index) = self.labels.of_node.get(node)
        {
            let of_label = self.ground_quads().entry(index);
            of_label.or_insert_with(|| (node, Vec::new())).0 = node;
        }
    }

    fn place_grounds(&mut self, scene: &mut Scene, index: usize, scale: f32) {
        let Some((node, quads)) = self.ground_quads().get_mut(&index) else {
            return;
        };
        let (node, mut quads) = (*node, std::mem::take(quads));
        self.paint_grounds(scene, (index, node), &mut quads, scale);
        self.ground_quads().insert(index, (node, quads));
    }

    fn paint_grounds(
        &mut self,
        scene: &mut Scene,
        (index, node): (usize, usize),
        quads: &mut Vec<QuadId>,
        scale: f32,
    ) {
        let (label, text) = (self.labels.all[index].as_ref(), self.labels.system.as_ref());
        let Spot { place, origin, .. } = self.labels.spots[index];
        let (Some(label), Some(text), Some(LabelPlace { layer, .. })) = (label, text, place) else {
            return;
        };
        let (corner, [left, top]) = (self.panes.corner_of(layer), origin);
        let mut shown = Vec::new();
        text.grounds(&label.paragraph, label.rows.clone(), &mut |rect, ground| {
            let rect = snap_from(corner, rect.at(left + rect.x, top + rect.y), scale);
            shown.push((rect, QuadStyle::fill(ground.color).radius(ground.radius)));
        });
        let under = self.quad_under(node, layer);
        let store = &mut scene[layer].quads;
        while quads.len() < shown.len() {
            let quad = paint_over(store, under, (Rect::default(), QuadStyle::default()));
            self.boxes.by_quad.insert((layer, quad), node);
            quads.push(quad);
        }
        let none = std::iter::repeat((Rect::default(), QuadStyle::default()));
        for (quad, (rect, style)) in quads.iter().zip(shown.into_iter().chain(none)) {
            store.set_rect(*quad, rect);
            store.set_style(*quad, style);
        }
    }

    fn remove_grounds(&mut self, scene: &mut Scene, index: usize, layer: LayerId) {
        let of_label = self.ground_quads().get_mut(&index);
        let quads = of_label.map_or_else(Vec::new, |(_, quads)| std::mem::take(quads));
        for quad in quads {
            scene[layer].quads.remove(quad);
            self.boxes.by_quad.remove((layer, quad));
        }
    }

    // What is selected is over the grounds, whichever of them came first.
    fn ground_under(&self, words: usize) -> Option<QuadId> {
        let index = self.labels.of_node.get(words)?;
        let kept = self.labels.ground_quads.as_ref()?;
        let quads: &QuadsOfLabels = kept.downcast_ref()?;
        quads.get(&index)?.1.first().copied()
    }
}

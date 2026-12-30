//! A part of a movie with a layer of its own: a picture that moves, or a drawing that changes.

use aratu_vector::Affine;
use aratu_vector::bounds::{Bounds, union};

use crate::stage::{Node, ROOT};

// The union of this box and another one is the other one.
pub(crate) const NOTHING: Bounds = [[f32::MAX; 2], [f32::MIN; 2]];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Veil {
    pub(crate) shown: Vec<(usize, [f32; 2])>,
    pub(crate) fades: Vec<(usize, usize)>,
}

// Nodes that move together, the first at the back. `bounds` and `room` are in their coordinate space, and
// `clip` and `covered` in that of the movie. `room` is how far one that changes may grow between two samples,
// and `scale` the largest at which it shows.
#[derive(Clone, Debug)]
pub(crate) struct Sprite {
    pub(crate) nodes: Vec<Node>,
    pub(crate) space: usize,
    pub(crate) is_still: bool,
    pub(crate) veil: Option<Veil>,
    pub(crate) clip: Option<Bounds>,
    pub(crate) bounds: Bounds,
    pub(crate) room: Bounds,
    pub(crate) covered: Bounds,
    pub(crate) scale: f32,
}

pub(crate) fn area([low, high]: Bounds) -> f32 {
    (high[0] - low[0]).max(0.0) * (high[1] - low[1]).max(0.0)
}

pub(crate) fn box_through(map: &Affine, [low, high]: Bounds) -> Bounds {
    let corners = [low, [high[0], low[1]], high, [low[0], high[1]]];
    let corners = corners.map(|corner| map.apply(corner));
    let all = corners.iter();
    all.fold(NOTHING, |all, corner| union(all, [*corner; 2]))
}

impl Sprite {
    pub(crate) fn new(node: Node, (space, clip): (usize, Option<Bounds>), is_still: bool) -> Self {
        Self {
            nodes: vec![node],
            space,
            is_still,
            veil: None,
            clip,
            bounds: NOTHING,
            room: NOTHING,
            covered: NOTHING,
            scale: 0.0,
        }
    }

    pub(crate) fn veiled(self) -> Self {
        let veil = self.nodes.first().map(|node| Veil {
            shown: node.shown.clone(),
            fades: node.fades.clone(),
        });
        Self { veil, ..self }
    }

    pub(crate) fn painted_in_place(
        nodes: Vec<Node>,
        (bounds, clip): (Bounds, Option<Bounds>),
        view: Bounds,
    ) -> Self {
        Self {
            nodes,
            space: ROOT,
            is_still: false,
            veil: None,
            clip,
            bounds,
            room: view,
            covered: bounds,
            scale: 1.0,
        }
    }

    pub(crate) fn area(&self) -> f32 {
        area(self.bounds) * self.scale * self.scale
    }

    pub(crate) fn is_ever_seen(&self) -> bool {
        self.area() > 0.0
    }

    pub(crate) fn is_painted_in_place(&self) -> bool {
        self.space == ROOT && !self.is_still
    }

    pub(crate) fn goes_with(&self, other: &Self) -> bool {
        self.space == other.space
            && self.is_still == other.is_still
            && self.veil == other.veil
            && self.clip == other.clip
    }

    pub(crate) fn absorb(&mut self, other: Self) {
        self.nodes.extend(other.nodes);
        self.bounds = union(self.bounds, other.bounds);
        self.room = union(self.room, other.room);
        self.covered = union(self.covered, other.covered);
        self.scale = self.scale.max(other.scale);
    }
}

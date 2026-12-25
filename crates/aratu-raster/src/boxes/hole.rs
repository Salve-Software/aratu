//! Shadows inside of a box: what is around a hole in it, blurred.

use super::SQUARE_RADIUS;
use crate::arcs::Arcs;
use crate::shadows::{ShadeRow, reach};

#[derive(Clone, Copy)]
pub(super) struct Hole {
    arcs: Arcs,
    middle: [f32; 2],
    deviation: f32,
}

impl Hole {
    pub(super) fn new(inside: &Arcs, middle: [f32; 2], spread: f32, deviation: f32) -> Self {
        let radii = inside.radii.map(|radius| {
            if radius > SQUARE_RADIUS {
                (radius - spread).max(0.0)
            } else {
                radius
            }
        });
        let half_size = inside.half_size.map(|side| (side - spread).max(0.0));
        Self {
            arcs: Arcs::new(half_size, radii),
            middle,
            deviation,
        }
    }

    pub(super) fn row(&self, y: f32) -> HoleRow {
        let is_there = self.arcs.half_size.iter().all(|side| *side > 0.0);
        let light = is_there.then(|| ShadeRow::new(&self.arcs, self.deviation, y - self.middle[1]));
        HoleRow {
            light,
            middle: self.middle[0],
        }
    }

    fn between_corners(&self, axis: usize) -> f32 {
        let corner = self.arcs.largest + reach(self.deviation);
        self.arcs.half_size[axis] - corner - self.middle[axis].abs()
    }

    pub(super) fn half_width_alike(&self) -> f32 {
        self.between_corners(0)
    }

    pub(super) fn half_height_alike(&self) -> f32 {
        self.between_corners(1)
    }
}

pub(super) struct HoleRow {
    light: Option<ShadeRow>,
    middle: f32,
}

impl HoleRow {
    pub(super) fn shade_at(&self, x: f32) -> f32 {
        let light = self.light.as_ref();
        1.0 - light.map_or(0.0, |light| light.at(x - self.middle))
    }
}

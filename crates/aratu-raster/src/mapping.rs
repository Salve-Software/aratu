//! From the points of a layer to the pixels of the target, and back.

use std::ops::Range;

use aratu_scene::{Placement, Rect};

use crate::canvas::Area;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mapping {
    pixels_right: [f32; 2],
    pixels_down: [f32; 2],
    origin: [f32; 2],
    stretch: [f32; 2],
    pub(crate) points_per_pixel: f32,
    pub(crate) opacity: f32,
}

impl Mapping {
    pub(crate) fn new(place: &Placement, scale: f32) -> Self {
        let Placement {
            offset: [x, y],
            transform,
            ..
        } = place;
        let [a, b, c, d] = transform.matrix.map(|side| side * scale);
        let from = transform.translate.map(|side| side * scale);
        Self {
            pixels_right: [a, b],
            pixels_down: [c, d],
            origin: [from[0] + a * x + c * y, from[1] + b * x + d * y],
            stretch: place.stretch,
            points_per_pixel: 1.0 / (scale * transform.scale()).max(f32::MIN_POSITIVE),
            opacity: place.opacity,
        }
    }

    pub(crate) fn is_upright(self) -> bool {
        let ([right, slant], [lean, down]) = (self.pixels_right, self.pixels_down);
        slant == 0.0 && lean == 0.0 && right > 0.0 && down > 0.0
    }

    pub(crate) fn stretched(self, rect: Rect) -> Rect {
        let [wider, taller] = self.stretch;
        Rect {
            w: rect.w + wider,
            h: rect.h + taller,
            ..rect
        }
    }

    pub(crate) fn to_pixels(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let (right, down) = (self.pixels_right, self.pixels_down);
        [0, 1].map(|axis| self.origin[axis] + right[axis] * x + down[axis] * y)
    }

    pub(crate) fn area_of(self, center: [f32; 2], half_size: [f32; 2]) -> Area {
        let center = self.to_pixels(center);
        let [wide, tall] = half_size;
        let [across, down] = [0, 1].map(|axis| {
            let reach =
                (self.pixels_right[axis] * wide).abs() + (self.pixels_down[axis] * tall).abs();
            pixels_between(center[axis] - reach, center[axis] + reach)
        });
        Area { across, down }
    }

    pub(crate) fn points_per_step(self) -> Option<[[f32; 2]; 2]> {
        let ([a, b], [c, d]) = (self.pixels_right, self.pixels_down);
        let determinant = a * d - b * c;
        let is_flat = determinant.abs() <= f32::EPSILON;
        (!is_flat).then(|| [[d, -b], [-c, a]].map(|step| step.map(|side| side / determinant)))
    }

    pub(crate) fn point_of(
        self,
        [x, y]: [i32; 2],
        [right, down]: [[f32; 2]; 2],
        from: [f32; 2],
    ) -> [f32; 2] {
        let from = self.to_pixels(from);
        let away = [x as f32 + 0.5 - from[0], y as f32 + 0.5 - from[1]];
        [0, 1].map(|axis| away[0] * right[axis] + away[1] * down[axis])
    }
}

pub(crate) fn pixels_between(low: f32, high: f32) -> Range<i32> {
    let [first, end] = [low, high].map(|edge| (edge - 0.5).ceil().clamp(-1e9, 1e9) as i32);
    first..end.max(first)
}

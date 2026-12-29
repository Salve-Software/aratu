//! From the points of a layer to the pixels of the target, and back.

use std::ops::Range;

use aratu_scene::{Placement, Rect};

use crate::canvas::Area;

const LEAST_VISIBLE_PART: f32 = 1.0 / 512.0;
pub(crate) const WHOLE_PIXEL_SLACK: f32 = 0.02;

// A layer may be scaled by more across than down. Its corners, lines and blurs grow by the smaller of
// both, as `points_per_pixel` has it, and `evened` lengths by what is left of the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mapping {
    pixels_right: [f32; 2],
    pixels_down: [f32; 2],
    origin: [f64; 2],
    pub(crate) stretch: [f32; 2],
    pub(crate) points_per_pixel: f32,
    even: [f32; 2],
    pub(crate) opacity: f32,
}

impl Mapping {
    pub(crate) fn new(place: &Placement, scale: f32, surface_corner: [i32; 2]) -> Self {
        let Placement {
            offset, transform, ..
        } = place;
        let [a, b, c, d] = transform.matrix.map(|side| side * scale);
        let from = transform.translate.map(|side| side * scale);
        let (least, even) = transform.least_scale();
        let mut mapping = Self {
            pixels_right: [a, b],
            pixels_down: [c, d],
            origin: [0, 1].map(|axis| f64::from(from[axis]) - f64::from(surface_corner[axis])),
            stretch: place.stretch,
            points_per_pixel: 1.0 / (scale * least),
            even,
            opacity: place.opacity,
        };
        mapping.origin = mapping.to_exact_pixels(*offset);
        mapping
    }

    pub(crate) fn is_upright(self) -> bool {
        let ([right, slant], [lean, down]) = (self.pixels_right, self.pixels_down);
        slant == 0.0 && lean == 0.0 && right > 0.0 && down > 0.0
    }

    pub(crate) fn evened(self, [across, down]: [f32; 2]) -> [f32; 2] {
        [across * self.even[0], down * self.even[1]]
    }

    pub(crate) fn unevened(self, [across, down]: [f32; 2]) -> [f32; 2] {
        [across / self.even[0], down / self.even[1]]
    }

    pub(crate) fn stretched(self, rect: Rect) -> Rect {
        let [wider, taller] = self.stretch;
        Rect {
            w: rect.w + wider,
            h: rect.h + taller,
            ..rect
        }
    }

    // In a long list, `f32` would round the same row in other ways for each surface it is in.
    fn to_exact_pixels(self, point: [f32; 2]) -> [f64; 2] {
        let [x, y] = point.map(f64::from);
        let (right, down) = (
            self.pixels_right.map(f64::from),
            self.pixels_down.map(f64::from),
        );
        [0, 1].map(|axis| self.origin[axis] + right[axis] * x + down[axis] * y)
    }

    pub(crate) fn to_pixels(self, point: [f32; 2]) -> [f32; 2] {
        self.to_exact_pixels(point).map(|side| side as f32)
    }

    fn reach(self, [wide, tall]: [f32; 2]) -> [f32; 2] {
        let (right, down) = (self.pixels_right, self.pixels_down);
        [0, 1].map(|axis| (right[axis] * wide).abs() + (down[axis] * tall).abs())
    }

    pub(crate) fn pixels_centered_in(self, center: [f32; 2], half_size: [f32; 2]) -> Area {
        let (center, reach) = (self.to_pixels(center), self.reach(half_size));
        let [across, down] = [0, 1]
            .map(|axis| pixels_between(center[axis] - reach[axis], center[axis] + reach[axis]));
        Area { across, down }
    }

    pub(crate) fn area_touched(self, Rect { x, y, w, h }: Rect) -> Area {
        let half_size = [w / 2.0, h / 2.0];
        let center = self.to_pixels([x + half_size[0], y + half_size[1]]);
        let reach = self.reach(half_size);
        let [across, down] = [0, 1].map(|axis| {
            let [low, high] = [center[axis] - reach[axis], center[axis] + reach[axis]];
            let first = (low + LEAST_VISIBLE_PART).floor() as i32;
            let end = (high - LEAST_VISIBLE_PART).ceil() as i32;
            first..end.max(first)
        });
        Area { across, down }
    }

    pub(crate) fn columns_and_origin(self) -> ([[f64; 2]; 2], [f64; 2]) {
        let columns = [self.pixels_right, self.pixels_down];
        (columns.map(|column| column.map(f64::from)), self.origin)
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

pub(crate) fn first_pixel_past(edge: f32) -> i32 {
    (edge - 0.5).ceil().clamp(-1e9, 1e9) as i32
}

pub(crate) fn pixels_between(low: f32, high: f32) -> Range<i32> {
    let [first, end] = [low, high].map(first_pixel_past);
    first..end.max(first)
}

pub(crate) fn whole_pixels_between(low: f32, high: f32) -> Range<i32> {
    let first = (low - WHOLE_PIXEL_SLACK).ceil() as i32;
    let end = (high + WHOLE_PIXEL_SLACK).floor() as i32;
    first..end.max(first)
}

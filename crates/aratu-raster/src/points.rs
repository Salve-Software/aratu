//! The points of a layer that pixels are at. Two pictures that share an edge ask with the same numbers, so
//! that each pixel there is in one of them.

use std::ops::Range;

use aratu_scene::Rect;

use crate::mapping::Mapping;

#[derive(Clone, Copy)]
pub(crate) struct Points {
    origin: [f64; 2],
    steps: [[f64; 2]; 2],
}

#[derive(Clone, Copy)]
pub(crate) struct Row {
    origin: f64,
    step: [f64; 2],
    start: [f64; 2],
}

fn from_origin(pixel: i32, origin: f64) -> f64 {
    f64::from(pixel) + 0.5 - origin
}

impl Points {
    pub(crate) fn of(mapping: Mapping) -> Option<Self> {
        mapping.points_per_step()?;
        let ([[a, b], [c, d]], origin) = mapping.columns_and_origin();
        let determinant = a * d - b * c;
        let steps = [[d, -b], [-c, a]].map(|step| step.map(|side| side / determinant));
        Some(Self { origin, steps })
    }

    pub(crate) fn row(self, pixel: i32) -> Row {
        let down = from_origin(pixel, self.origin[1]);
        Row {
            origin: self.origin[0],
            step: self.steps[0],
            start: self.steps[1].map(|step| down * step),
        }
    }

    pub(crate) fn at(self, [x, y]: [i32; 2]) -> [f64; 2] {
        self.row(y).at(x)
    }
}

impl Row {
    fn at(self, pixel: i32) -> [f64; 2] {
        let across = from_origin(pixel, self.origin);
        [0, 1].map(|axis| across * self.step[axis] + self.start[axis])
    }

    // Those in the middle need no look, as a line goes through a box once.
    pub(crate) fn pixels_in(self, rect: Rect, pixels: &Range<i32>) -> Range<i32> {
        let ends = [(rect.x, rect.w), (rect.y, rect.h)].map(ends);
        let is_inside = |pixel: &i32| {
            let point = self.at(*pixel);
            ends[0].contains(&point[0]) && ends[1].contains(&point[1])
        };
        let first = pixels.clone().find(is_inside).unwrap_or(pixels.end);
        let last = (first..pixels.end).rev().find(is_inside);
        first..last.map_or(first, |last| last + 1)
    }

    pub(crate) fn parts_of(self, rect: Rect) -> impl Fn(i32) -> [f32; 2] {
        let sides = [rect.w, rect.h].map(f64::from);
        let step = [0, 1].map(|axis| self.step[axis] / sides[axis]);
        let corner = [rect.x, rect.y].map(f64::from);
        let start = [0, 1].map(|axis| (self.start[axis] - corner[axis]) / sides[axis]);
        move |pixel| {
            let across = from_origin(pixel, self.origin);
            [0, 1].map(|axis| (across * step[axis] + start[axis]) as f32)
        }
    }
}

fn ends((from, side): (f32, f32)) -> Range<f64> {
    f64::from(from)..f64::from(from) + f64::from(side)
}

pub(crate) fn part_of(point: f64, from: f32, side: f32) -> Option<f32> {
    let is_inside = ends((from, side)).contains(&point);
    is_inside.then(|| ((point - f64::from(from)) / f64::from(side)) as f32)
}

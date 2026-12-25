//! Boxes of a layer that is turned, where each pixel has a color to compute but the ones well inside.

use std::ops::Range;

use super::{Look, Paint};
use crate::blend::{self, pack, put};
use crate::canvas::{Area, Canvas};
use crate::mapping::Mapping;

// The largest box inside of a circle leaves this part of its radius on each side.
const CORNER_LOSS: f32 = 0.3;

pub(super) struct TurnedRow {
    pub(super) y: i32,
    pub(super) across: Range<i32>,
    first_point: [f32; 2],
    step: [f32; 2],
}

pub(super) fn each_turned_row(
    look: &Look,
    clip: &Area,
    mapping: Mapping,
    mut visit: impl FnMut(&TurnedRow),
) {
    let Some(steps) = mapping.points_per_step() else {
        return;
    };
    let in_pixels = |points: [f32; 2]| {
        let points = mapping.evened(points);
        points.map(|side| side / mapping.points_per_pixel)
    };
    let reach = look.reach().map(|side| side * mapping.points_per_pixel);
    let reach = mapping.unevened(reach);
    let Area { across, down } = mapping
        .pixels_centered_in(look.center_in_layer, reach)
        .within(clip);
    for y in down {
        let first = mapping.point_of([across.start, y], steps, look.center_in_layer);
        visit(&TurnedRow {
            y,
            across: across.clone(),
            first_point: in_pixels(first),
            step: in_pixels(steps[0]),
        });
    }
}

impl TurnedRow {
    pub(super) fn point_at(&self, x: i32) -> [f32; 2] {
        let steps = (x - self.across.start) as f32;
        [0, 1].map(|axis| self.first_point[axis] + self.step[axis] * steps)
    }

    fn pixels_within(&self, half_size: [f32; 2]) -> Option<Range<i32>> {
        let (mut from, mut to) = (0.0_f32, self.across.len() as f32 - 1.0);
        for (axis, half_side) in half_size.into_iter().enumerate() {
            let (first, step) = (self.first_point[axis], self.step[axis]);
            if half_side <= 0.0 {
                return None;
            }
            if step.abs() < 1e-9 {
                if first.abs() > half_side {
                    return None;
                }
                continue;
            }
            let ends = [-half_side, half_side].map(|end| (end - first) / step);
            from = from.max(ends[0].min(ends[1]));
            to = to.min(ends[0].max(ends[1]));
        }
        let [start, end] =
            [from.ceil(), to.floor() + 1.0].map(|end| self.across.start + end as i32);
        (start < end).then_some(start..end)
    }
}

impl Look<'_> {
    pub(super) fn paint_turned(&self, canvas: &mut Canvas<'_>, clip: &Area, mapping: Mapping) {
        let border = match self.paint {
            Paint::Fill => Some(0.0),
            Paint::Border { width } => Some(width),
            Paint::Gradient { .. }
            | Paint::Ramp(_)
            | Paint::Shadow { .. }
            | Paint::InnerShadow(_) => None,
        };
        let core = border.map(|border| {
            let inset = 0.5 + border + CORNER_LOSS * (self.arcs.largest - border).max(0.0);
            self.arcs.half_size.map(|side| side - inset)
        });
        let fill = pack(self.fill);
        each_turned_row(self, clip, mapping, |row| {
            let core = core.and_then(|core| row.pixels_within(core));
            let core = core.unwrap_or(row.across.end..row.across.end);
            self.paint_pixels(canvas, row, row.across.start..core.start);
            blend::fill(canvas.row(row.y, &core), fill);
            self.paint_pixels(canvas, row, core.end..row.across.end);
        });
    }

    pub(super) fn paint_pixels(
        &self,
        canvas: &mut Canvas<'_>,
        row: &TurnedRow,
        pixels: Range<i32>,
    ) {
        let [wide, tall] = self.reach();
        let points = pixels.clone().map(|x| row.point_at(x));
        for (pixel, at) in canvas.row(row.y, &pixels).iter_mut().zip(points) {
            if at[0].abs() < wide && at[1].abs() < tall {
                let (color, coverage) = self.color_and_coverage(at);
                put(pixel, color, coverage);
            }
        }
    }
}

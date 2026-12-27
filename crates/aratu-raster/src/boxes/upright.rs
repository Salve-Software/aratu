//! Boxes whose edges are along the pixels, painted by rows: most of a row has one color.

use std::ops::Range;

use aratu_scene::Corners;

use super::{Look, Paint, SQUARE_RADIUS};
use crate::blend::{self, Color, over, pack, scaled};
use crate::canvas::{Area, Canvas, cut};
use crate::mapping::{Mapping, WHOLE_PIXEL_SLACK, pixels_between};
use crate::shadows::{self, ShadeRow, ShadowMasks};

const LEAST_VISIBLE_CHANGE: f32 = 1.0 / 1024.0;
const FIXED_ONE: f32 = 65_536.0;

pub(super) struct Upright {
    center: [f32; 2],
    reached: Area,
    shown: Area,
    hidden: Area,
}

impl Upright {
    pub(super) fn new(look: &Look, clip: &Area, mapping: Mapping, hidden: Area) -> Self {
        let (center, reach) = (mapping.to_pixels(look.center_in_layer), look.reach());
        let [across, down] = [0, 1]
            .map(|axis| pixels_between(center[axis] - reach[axis], center[axis] + reach[axis]));
        let reached = Area { across, down };
        Self {
            center,
            shown: reached.within(clip),
            reached,
            hidden,
        }
    }

    fn parts_not_hidden(&self, y: i32, across: &Range<i32>) -> [Range<i32>; 2] {
        if !self.hidden.down.contains(&y) {
            return [across.clone(), across.end..across.end];
        }
        let hidden = cut(&self.hidden.across, across);
        [across.start..hidden.start, hidden.end..across.end]
    }

    fn around_center(&self, half_width: f32, across: &Range<i32>) -> Range<i32> {
        let [center, _] = self.center;
        let pixels = cut(
            &pixels_between(center - half_width, center + half_width),
            across,
        );
        if pixels.is_empty() {
            across.end..across.end
        } else {
            pixels
        }
    }

    fn reached_past(&self, look: &Look, corner: Corners) -> [f32; 2] {
        let from_center = |axis: usize, pixels: &Range<i32>, is_before: bool| {
            if is_before {
                self.center[axis] - pixels.start as f32
            } else {
                pixels.end as f32 - self.center[axis]
            }
        };
        let Area { across, down } = &self.reached;
        let (is_left, is_top) = (
            Corners::LEFT.contains(corner),
            Corners::TOP.contains(corner),
        );
        let [wide, tall] = look.arcs.half_size;
        [
            from_center(0, across, is_left) - wide,
            from_center(1, down, is_top) - tall,
        ]
    }
}

#[derive(Default)]
pub(super) struct RowColors {
    reached: Range<i32>,
    left: Vec<u32>,
    middle: Range<i32>,
    fill: u32,
    right: Vec<u32>,
}

impl RowColors {
    fn fill_with(&mut self, place: &Upright, look: impl Fn(f32) -> (Color, f32)) {
        let color_at = |beside: f32| {
            let (color, coverage) = look(beside);
            pack(color.map(|channel| channel * coverage))
        };
        let color_of = |x: i32| color_at(x as f32 + 0.5 - place.center[0]);
        let Range { start, end } = self.reached;
        self.left.clear();
        self.left.extend((start..self.middle.start).map(color_of));
        self.right.clear();
        self.right.extend((self.middle.end..end).map(color_of));
        self.fill = color_at(0.0);
    }

    // Those that are worked out one by one.
    #[cfg(test)]
    pub(super) fn edges(&self) -> usize {
        self.left.len() + self.right.len()
    }

    fn paint(&self, canvas: &mut Canvas<'_>, y: i32, place: &Upright) {
        let Range { start, end } = self.reached;
        blend::fill_each(canvas.row(y, &(start..self.middle.start)), &self.left);
        for part in place.parts_not_hidden(y, &self.middle) {
            blend::fill(canvas.row(y, &part), self.fill);
        }
        blend::fill_each(canvas.row(y, &(self.middle.end..end)), &self.right);
    }
}

impl Look<'_> {
    pub(super) fn is_made_of_whole_pixels(&self, place: &Upright) -> bool {
        let is_whole = |side: f32| (side - side.round()).abs() < WHOLE_PIXEL_SLACK;
        let is_square = self.arcs.largest <= SQUARE_RADIUS;
        let has_whole_lines = match self.paint {
            Paint::Fill => true,
            Paint::Border { width } => is_whole(width),
            Paint::Gradient { .. }
            | Paint::Ramp(_)
            | Paint::Shadow { .. }
            | Paint::InnerShadow(_) => false,
        };
        is_square
            && has_whole_lines
            && (place.center.iter().zip(self.arcs.half_size))
                .all(|(center, side)| is_whole(center - side) && is_whole(2.0 * side))
    }

    pub(super) fn paint_strips(&self, canvas: &mut Canvas<'_>, place: &Upright) {
        let border = match self.paint {
            Paint::Border { width } => width.round() as i32,
            _ => 0,
        };
        let Upright { reached, shown, .. } = place;
        let (left, right) = (reached.across.start + border, reached.across.end - border);
        let inner = cut(&(left..right), &shown.across);
        let (line, fill) = (pack(self.end), pack(self.fill));
        for y in shown.down.clone() {
            let is_line = y < reached.down.start + border || y >= reached.down.end - border;
            if is_line || left >= right {
                blend::fill(canvas.row(y, &shown.across), line);
                continue;
            }
            blend::fill(canvas.row(y, &(shown.across.start..inner.start)), line);
            for part in place.parts_not_hidden(y, &inner) {
                blend::fill(canvas.row(y, &part), fill);
            }
            blend::fill(canvas.row(y, &(inner.end..shown.across.end)), line);
        }
    }

    pub(super) fn paint_rows(&self, canvas: &mut Canvas<'_>, place: &Upright) {
        let (mut row, mut was_repeated) = (RowColors::default(), false);
        for y in place.shown.down.clone() {
            let below = y as f32 + 0.5 - place.center[1];
            let is_repeated = self.repeats_rows_at(below);
            if !(was_repeated && is_repeated) {
                self.work_out(&mut row, place, below);
            }
            was_repeated = is_repeated;
            row.paint(canvas, y, place);
            if let Some(change) = self.change_across() {
                let first = [row.middle.start as f32 + 0.5 - place.center[0], below];
                let pixels = canvas.row(y, &row.middle);
                match self.paint {
                    Paint::Ramp(ramp) => ramp.blend_row(pixels, first, self.coverage(first)),
                    _ => self.blend_change(pixels, first, change),
                }
            }
        }
    }

    pub(super) fn work_out(&self, row: &mut RowColors, place: &Upright, below: f32) {
        row.reached = place.around_center(self.half_width_reached(below), &place.shown.across);
        row.middle = place.around_center(self.half_width_alike(below), &row.reached);
        match self.paint {
            Paint::Shadow { deviation } => {
                let shades = ShadeRow::new(&self.arcs, deviation, below);
                row.fill_with(place, |beside| (self.fill, shades.at(beside)));
            }
            Paint::InnerShadow(hole) => {
                let shades = hole.row(below);
                row.fill_with(place, |beside| {
                    let coverage = self.coverage([beside, below]);
                    (self.fill, shades.shade_at(beside) * coverage)
                });
            }
            _ => row.fill_with(place, |beside| self.color_and_coverage([beside, below])),
        }
        if self.change_across().is_some() {
            row.fill = 0;
        }
    }

    fn repeats_rows_at(&self, below: f32) -> bool {
        let border = match self.paint {
            Paint::Fill => 0.0,
            Paint::Border { width } => width,
            Paint::InnerShadow(hole) if below.abs() < hole.half_height_alike() => 0.0,
            Paint::Gradient { .. }
            | Paint::Ramp(_)
            | Paint::Shadow { .. }
            | Paint::InnerShadow(_) => return false,
        };
        let [_, tall] = self.arcs.half_size;
        below.abs() <= tall - self.arcs.largest.max(border + 0.5)
    }

    fn half_width_reached(&self, below: f32) -> f32 {
        let [_, tall] = self.arcs.half_size;
        let is_cut = self.arcs.is_even() && below.abs() > tall - self.arcs.largest;
        match self.paint {
            Paint::Shadow { .. } => f32::INFINITY,
            _ if is_cut => self.arcs.half_width_between(below, -0.5),
            _ => f32::INFINITY,
        }
    }

    fn half_width_alike(&self, below: f32) -> f32 {
        let ([wide, tall], below) = (self.arcs.half_size, below.abs());
        let radius = self.arcs.largest;
        let border = match self.paint {
            Paint::Shadow { deviation } => return wide - radius - shadows::reach(deviation),
            Paint::Gradient { .. } | Paint::Ramp(_) if below > tall => return 0.0,
            Paint::Border { width } => width,
            _ => 0.0,
        };
        let alike = if below > tall - radius {
            self.arcs.half_width_between(below, border + 0.5)
        } else {
            (wide - border - 0.5).max(wide - tall + below)
        };
        match self.paint {
            Paint::InnerShadow(hole) => alike.min(hole.half_width_alike()),
            _ => alike,
        }
    }

    fn change_across(&self) -> Option<f32> {
        let (change, least) = match self.paint {
            Paint::Gradient {
                change_per_pixel: [change, _],
            } => (change, LEAST_VISIBLE_CHANGE),
            Paint::Ramp(ramp) => (ramp.change_per_pixel[0], 0.5),
            _ => return None,
        };
        let is_visible = (change * self.arcs.half_size[0]).abs() > least;
        is_visible.then_some(change)
    }

    fn blend_change(&self, row: &mut [u32], first: [f32; 2], change: f32) {
        let (color, coverage) = self.color_and_coverage(first);
        let fixed = |value: f32| (value * 255.0 * FIXED_ONE) as i32;
        let start = color.map(|channel| fixed(channel * coverage) + fixed(0.5 / 255.0));
        let step = [0, 1, 2, 3]
            .map(|channel| fixed((self.fill[channel] - self.end[channel]) * change * coverage));
        let is_opaque = self.fill[3].min(self.end[3]) >= 1.0 && coverage >= 1.0;
        for (at, pixel) in (0..).zip(row) {
            let channel = |channel: usize| ((start[channel] + step[channel] * at) >> 16) as u32;
            let color = channel(0) | channel(1) << 8 | channel(2) << 16 | channel(3) << 24;
            *pixel = if is_opaque {
                color
            } else {
                over(*pixel, color)
            };
        }
    }

    pub(super) fn paint_shadow(
        &self,
        canvas: &mut Canvas<'_>,
        place: &Upright,
        deviation: f32,
        masks: &mut ShadowMasks,
    ) {
        let Upright { reached, shown, .. } = place;
        let ink = pack(self.fill);
        let [top_left, top_right, bottom_left, bottom_right] = self.arcs.radii;
        let mut mask_of = |(corner, radius): (Corners, f32)| {
            let past = place.reached_past(self, corner);
            masks.corner(self.arcs.half_size, radius, deviation, past)
        };
        let upper = [
            (Corners::TOP_LEFT, top_left),
            (Corners::TOP_RIGHT, top_right),
        ];
        let lower = [
            (Corners::BOTTOM_LEFT, bottom_left),
            (Corners::BOTTOM_RIGHT, bottom_right),
        ];
        let [upper, lower] = [upper, lower].map(|corners| corners.map(&mut mask_of));
        for y in shown.down.clone() {
            let (from_top, from_bottom) = (y - reached.down.start, reached.down.end - 1 - y);
            let masks = if from_top < from_bottom {
                &upper
            } else {
                &lower
            };
            let [left, right] = [0, 1].map(|at| masks[at].row(from_top.min(from_bottom) as usize));
            let Range { start, end } = reached.across;
            let near_left = cut(&(start..start + left.len() as i32), &shown.across);
            let near_right = cut(&(end - right.len() as i32..end), &shown.across);
            let middle = scaled(ink, u32::from(left[left.len() - 1]));
            blend::fill(canvas.row(y, &(near_left.end..near_right.start)), middle);
            let levels = left.iter().skip((near_left.start - start) as usize);
            blend::fill_masked(canvas.row(y, &near_left), levels, ink);
            let levels = right.iter().skip((end - near_right.end) as usize);
            blend::fill_masked(canvas.row(y, &near_right).iter_mut().rev(), levels, ink);
        }
    }
}

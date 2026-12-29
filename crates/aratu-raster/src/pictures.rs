//! Pictures: a row at a time where nothing turns them, and pixel by pixel where something does.

mod rows;
#[cfg(test)]
mod tests;

use std::ops::Range;

use aratu_scene::{ImageStyle, Rect};

use self::rows::{Rows, Sample};
use crate::arcs::Arcs;
use crate::blend::{Color, fill_texels, put, scaled, texel_over};
use crate::canvas::{Area, Canvas};
use crate::mapping::Mapping;
use crate::points::{Points, part_of};
use crate::textures::{Texels, each_pixel_in};

pub(crate) struct Picture<'a> {
    rect: Rect,
    rgba: &'a [u8],
    size: [u32; 2],
    source: [f32; 4],
    arcs: Arcs,
    opacity: f32,
}

impl<'a> Picture<'a> {
    pub(crate) fn new(
        rect: Rect,
        style: &ImageStyle,
        mapping: Mapping,
        (rgba, size): (&'a [u8], [u32; 2]),
    ) -> Option<Self> {
        let rect = mapping.stretched(rect);
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return None;
        }
        let in_pixels = |points: f32| points / mapping.points_per_pixel;
        let half_size = mapping.evened([rect.w, rect.h]);
        let half_size = half_size.map(|side| in_pixels(side / 2.0));
        let radii = style.radii().within([rect.w, rect.h]).map(in_pixels);
        Some(Self {
            rect,
            rgba,
            size,
            source: style.source_in([rect.w, rect.h], mapping.stretch, size),
            arcs: Arcs::new(half_size, radii),
            opacity: mapping.opacity,
        })
    }

    pub(crate) fn paint(&self, canvas: &mut Canvas<'_>, clip: &Area, mapping: Mapping) {
        match bytemuck::try_cast_slice(self.rgba) {
            Ok(texels) if mapping.is_upright() => self.paint_rows(canvas, clip, mapping, texels),
            _ => self.paint_each_pixel(canvas, clip, mapping),
        }
    }

    fn texel_at(&self, axis: usize, part: f32) -> f32 {
        let (low, side) = (self.source[axis], self.source[axis + 2]);
        let (first, last) = (low + 0.5, low + side - 0.5);
        (low + part * side).clamp(first, last.max(first))
    }

    fn coverage(&self, part_of_rect: [f32; 2]) -> f32 {
        let at = [0, 1].map(|axis| {
            let from_middle = part_of_rect[axis] * 2.0 - 1.0;
            from_middle * self.arcs.half_size[axis]
        });
        if self.arcs.is_square_near(at) {
            return 1.0;
        }
        (0.5 - self.arcs.distance_past(at)).clamp(0.0, 1.0)
    }

    fn paint_each_pixel(&self, canvas: &mut Canvas<'_>, clip: &Area, mapping: Mapping) {
        let image = Texels::Picture {
            rgba: self.rgba,
            size: self.size,
        };
        each_pixel_in(clip, mapping, self.rect, |[x, y], parts| {
            let color: Color = image.sample([0, 1].map(|axis| self.texel_at(axis, parts[axis])));
            let color = color.map(|channel| channel * self.opacity);
            let pixel = &mut canvas.row(y, &(x..x + 1))[0];
            put(pixel, color, self.coverage(parts));
        });
    }

    fn paint_rows(&self, canvas: &mut Canvas<'_>, clip: &Area, mapping: Mapping, texels: &[u32]) {
        let Some(parts) = Parts::new(self.rect, clip, mapping) else {
            return;
        };
        let sample =
            |axis: usize, part: &f32| Sample::new(self.texel_at(axis, *part), self.size[axis]);
        let columns: Vec<_> = parts.across.iter().map(|part| sample(0, part)).collect();
        let mut rows = Rows::new(texels, self.size[0] as usize, &columns);
        let level = |coverage: f32| (coverage * self.opacity.min(1.0) * 255.0 + 0.5) as u32;
        for (y, down) in parts.area.down.clone().zip(&parts.down) {
            let colors = rows.at(sample(1, down));
            let pixels = canvas.row(y, &parts.area.across);
            let Covered { some, all } = self.covered(&parts.across, *down);
            for at in (some.start..all.start).chain(all.end..some.end) {
                let coverage = self.coverage([parts.across[at], *down]);
                pixels[at] = texel_over(pixels[at], scaled(colors[at], level(coverage)));
            }
            fill_texels(&mut pixels[all.clone()], &colors[all], level(1.0));
        }
    }

    fn covered(&self, across: &[f32], down: f32) -> Covered {
        let ([wide, tall], whole) = (self.arcs.half_size, 0..across.len());
        if self.arcs.largest <= 0.0 {
            return Covered {
                some: whole.clone(),
                all: whole,
            };
        }
        let row = (down * 2.0 - 1.0) * tall;
        let inside = |by: f32| {
            let half_width = self.arcs.half_width_inside(row, by);
            let from_middle = |part: &f32| (part * 2.0 - 1.0) * wide;
            let first = across.partition_point(|part| from_middle(part) < -half_width);
            let end = across.partition_point(|part| from_middle(part) <= half_width);
            first..end.max(first)
        };
        let some = if self.arcs.is_even() {
            inside(-0.5)
        } else {
            whole
        };
        let all = if row.abs() < tall - 0.5 {
            inside(0.5)
        } else {
            some.end..some.end
        };
        Covered { some, all }
    }
}

// The pixels of a row that round corners leave something of, and among them those left as they are.
struct Covered {
    some: Range<usize>,
    all: Range<usize>,
}

// The pixels of an upright picture in a clip, and how far along the picture their centers are.
struct Parts {
    area: Area,
    across: Vec<f32>,
    down: Vec<f32>,
}

impl Parts {
    fn new(rect: Rect, clip: &Area, mapping: Mapping) -> Option<Self> {
        let points = Points::of(mapping)?;
        let (corner, rect_size) = ([rect.x, rect.y], [rect.w, rect.h]);
        let half_size = rect_size.map(|side| side / 2.0);
        let center = [rect.x + half_size[0], rect.y + half_size[1]];
        let near = mapping.pixels_centered_in(center, half_size);
        let area = near.wider_by_a_pixel().within(clip);
        let parts = |axis: usize, pixels: &Range<i32>| -> (i32, Vec<f32>) {
            let part =
                |pixel: i32| part_of(points.at([pixel; 2])[axis], corner[axis], rect_size[axis]);
            let is_outside = |pixel: &i32| part(*pixel).is_none();
            let first = pixels
                .clone()
                .find(|pixel| !is_outside(pixel))
                .unwrap_or(pixels.end);
            (first, (first..pixels.end).map_while(part).collect())
        };
        let (left, across) = parts(0, &area.across);
        let (top, down) = parts(1, &area.down);
        let area = Area::new([left, top], [across.len() as u32, down.len() as u32]);
        (!area.is_empty()).then_some(Self { area, across, down })
    }
}

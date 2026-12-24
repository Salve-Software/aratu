//! Pictures: a row at a time where nothing turns them, and pixel by pixel where something does.

mod rows;
#[cfg(test)]
mod tests;

use std::ops::Range;

use aratu_scene::{Corners, ImageStyle, Rect};

use self::rows::{Rows, Sample};
use crate::blend::{Color, fill_texels, put, scaled, texel_over};
use crate::canvas::{Area, Canvas};
use crate::mapping::Mapping;
use crate::textures::{Texels, each_pixel_in};

pub(crate) struct Picture<'a> {
    rect: Rect,
    rgba: &'a [u8],
    size: [u32; 2],
    source: [f32; 4],
    half_size: [f32; 2],
    radius: f32,
    rounded: Corners,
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
        let half_size = [rect.w, rect.h].map(|side| side / 2.0 / mapping.points_per_pixel);
        let radius = style.corner_radius() / mapping.points_per_pixel;
        Some(Self {
            rect,
            rgba,
            size,
            source: style.source_in([rect.w, rect.h], mapping.stretch, size),
            half_size,
            radius: radius.min(half_size[0].min(half_size[1])),
            rounded: style.rounded(),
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
        let from_middle = part_of_rect.map(|part| part * 2.0 - 1.0);
        if self.radius <= 0.0 || !is_near_round_corner(self.rounded, from_middle) {
            return 1.0;
        }
        let past = [0, 1].map(|axis| {
            let from_middle = (from_middle[axis] * self.half_size[axis]).abs();
            (from_middle - self.half_size[axis] + self.radius).max(0.0)
        });
        (self.radius + 0.5 - past[0].hypot(past[1])).clamp(0.0, 1.0)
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
        for (y, down) in parts.area.down.clone().zip(&parts.down) {
            let colors = rows.at(sample(1, down));
            let pixels = canvas.row(y, &parts.area.across);
            self.blend_row(pixels, colors, |at| {
                self.coverage([parts.across[at], *down])
            });
        }
    }

    // Only the ends of a row are not covered whole.
    fn blend_row(&self, pixels: &mut [u32], colors: &[u32], coverage: impl Fn(usize) -> f32) {
        let level = |coverage: f32| (coverage * self.opacity.min(1.0) * 255.0 + 0.5) as u32;
        let is_whole = |at: &usize| self.radius <= 0.0 || coverage(*at) >= 1.0;
        let first = (0..pixels.len()).find(is_whole).unwrap_or(pixels.len());
        let end = (first..pixels.len())
            .rfind(is_whole)
            .map_or(first, |last| last + 1);
        for at in (0..first).chain(end..pixels.len()) {
            pixels[at] = texel_over(pixels[at], scaled(colors[at], level(coverage(at))));
        }
        fill_texels(&mut pixels[first..end], &colors[first..end], level(1.0));
    }
}

// The pixels of an upright picture in a clip, and how far along the picture their centers are.
struct Parts {
    area: Area,
    across: Vec<f32>,
    down: Vec<f32>,
}

impl Parts {
    fn new(rect: Rect, clip: &Area, mapping: Mapping) -> Option<Self> {
        let steps = mapping.points_per_step()?;
        let rect_size = [rect.w, rect.h];
        let half_size = rect_size.map(|side| side / 2.0);
        let center = [rect.x + half_size[0], rect.y + half_size[1]];
        let area = mapping.pixels_centered_in(center, half_size).within(clip);
        let parts = |axis: usize, pixels: &Range<i32>| -> (i32, Vec<f32>) {
            let part = |pixel: i32| {
                mapping.point_of([pixel; 2], steps, center)[axis] / rect_size[axis] + 0.5
            };
            let is_inside = |pixel: &i32| (0.0..1.0).contains(&part(*pixel));
            let first = pixels.clone().find(is_inside).unwrap_or(pixels.end);
            let inside = (first..pixels.end).take_while(is_inside);
            (first, inside.map(part).collect())
        };
        let (left, across) = parts(0, &area.across);
        let (top, down) = parts(1, &area.down);
        let area = Area::new([left, top], [across.len() as u32, down.len() as u32]);
        (!area.is_empty()).then_some(Self { area, across, down })
    }
}

fn is_near_round_corner(rounded: Corners, [x, y]: [f32; 2]) -> bool {
    rounded.contains(match (x < 0.0, y < 0.0) {
        (true, true) => Corners::TOP_LEFT,
        (false, true) => Corners::TOP_RIGHT,
        (true, false) => Corners::BOTTOM_LEFT,
        (false, false) => Corners::BOTTOM_RIGHT,
    })
}

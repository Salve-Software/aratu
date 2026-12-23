//! Glyphs and pictures, which sample a texture.

use aratu_render::AtlasChange;
use aratu_scene::{AtlasRegion, Corners, GlyphStyle, Image, ImageStyle, Rect};

use crate::blend::{self, Color, pack, premultiplied, put};
use crate::canvas::{Area, Canvas};
use crate::mapping::Mapping;

const WHOLE_PIXEL_SLACK: f32 = 0.02;

#[derive(Clone, Copy)]
pub(crate) struct Texels<'a> {
    size: [usize; 2],
    bytes_each: usize,
    bytes: &'a [u8],
}

impl<'a> Texels<'a> {
    pub(crate) fn of(image: &'a Image) -> Self {
        Self {
            size: [image.width(), image.height()].map(|side| side as usize),
            bytes_each: 4,
            bytes: image.pixels(),
        }
    }

    fn row(&self, [x, y]: [usize; 2], width: usize) -> &[u8] {
        &self.bytes[(y * self.size[0] + x) * self.bytes_each..][..width * self.bytes_each]
    }

    fn sample<const N: usize>(&self, [u, v]: [f32; 2]) -> [f32; N] {
        let [wide, tall] = self.size.map(|side| side as i32 - 1);
        let (left, top) = ((u - 0.5).floor(), (v - 0.5).floor());
        let (across, down) = (u - 0.5 - left, v - 0.5 - top);
        let texel = |right: i32, below: i32| {
            let x = (left as i32 + right).clamp(0, wide);
            let y = (top as i32 + below).clamp(0, tall);
            self.row([x as usize, y as usize], 1)
        };
        let corners = [texel(0, 0), texel(1, 0), texel(0, 1), texel(1, 1)];
        std::array::from_fn(|channel| {
            let [a, b, c, d] = corners.map(|texel| f32::from(texel[channel]));
            let (above, below) = (a + (b - a) * across, c + (d - c) * across);
            (above + (below - above) * down) / 255.0
        })
    }
}

// A copy of the scene's, whose thread writes the next letters while these are drawn.
#[derive(Default)]
pub(crate) struct Atlas {
    size: [usize; 2],
    coverage: Vec<u8>,
}

impl Atlas {
    pub(crate) fn update(&mut self, part: &AtlasChange<'_>) {
        if part.fresh {
            self.size = [part.size.0, part.size.1].map(|side| side as usize);
            self.coverage.clear();
            self.coverage.resize(self.size[0] * self.size[1], 0);
        }
        let AtlasRegion { x, y, width, .. } = part.region;
        let [x, y, width] = [x, y, width].map(|side| side as usize);
        for (y, row) in (y..).zip(part.texels.chunks_exact(width.max(1))) {
            self.coverage[y * self.size[0] + x..][..width].copy_from_slice(row);
        }
    }

    pub(crate) fn texels(&self) -> Texels<'_> {
        Texels {
            size: self.size,
            bytes_each: 1,
            bytes: &self.coverage,
        }
    }
}

pub(crate) fn paint_glyph(
    canvas: &mut Canvas<'_>,
    clip: &Area,
    mapping: Mapping,
    rect: Rect,
    style: &GlyphStyle,
    atlas: Texels<'_>,
) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let color = premultiplied(style.color, mapping.opacity);
    let [x, y, width, height] = style.atlas.map(usize::from);
    let Some([left, top]) = first_pixel_if_unscaled(mapping, rect, [width, height]) else {
        let [x, y, width, height] = style.atlas.map(f32::from);
        return each_pixel_in(clip, mapping, rect, |[px, py], [across, down]| {
            let [coverage] = atlas.sample([x + across * width, y + down * height]);
            put(&mut canvas.row(py, &(px..px + 1))[0], color, coverage);
        });
    };
    let glyph = Area {
        across: left..left + width as i32,
        down: top..top + height as i32,
    };
    let Area { across, down } = glyph.within(clip);
    for row in down {
        let [from, below] = [across.start - left, row - top].map(|side| side as usize);
        let levels = atlas.row([x + from, y + below], across.len());
        blend::fill_masked(canvas.row(row, &across), levels.iter(), pack(color));
    }
}

pub(crate) fn paint_picture(
    canvas: &mut Canvas<'_>,
    clip: &Area,
    mapping: Mapping,
    rect: Rect,
    style: &ImageStyle,
    image: Texels<'_>,
) {
    let rect = mapping.stretched(rect);
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let [x, y, width, height] = style.source.map(f32::from);
    let half_size = [rect.w, rect.h].map(|side| side / 2.0 / mapping.points_per_pixel);
    let radius = style.corner_radius() / mapping.points_per_pixel;
    let radius = radius.min(half_size[0].min(half_size[1]));
    let within_source = |at: f32, low: f32, side: f32| {
        let (first, last) = (low + 0.5, low + side - 0.5);
        at.clamp(first, last.max(first))
    };
    each_pixel_in(clip, mapping, rect, |[px, py], [across, down]| {
        let color: Color = image.sample([
            within_source(x + across * width, x, width),
            within_source(y + down * height, y, height),
        ]);
        let [beside, below] = [across, down].map(|part| part * 2.0 - 1.0);
        let coverage = if radius > 0.0 && is_near_round_corner(style.rounded(), [beside, below]) {
            let past = [beside * half_size[0], below * half_size[1]];
            let past = [0, 1].map(|axis| (past[axis].abs() - half_size[axis] + radius).max(0.0));
            (radius + 0.5 - past[0].hypot(past[1])).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let color = color.map(|channel| channel * mapping.opacity);
        put(&mut canvas.row(py, &(px..px + 1))[0], color, coverage);
    });
}

fn is_near_round_corner(rounded: Corners, [x, y]: [f32; 2]) -> bool {
    rounded.contains(match (x < 0.0, y < 0.0) {
        (true, true) => Corners::TOP_LEFT,
        (false, true) => Corners::TOP_RIGHT,
        (true, false) => Corners::BOTTOM_LEFT,
        (false, false) => Corners::BOTTOM_RIGHT,
    })
}

fn first_pixel_if_unscaled(mapping: Mapping, rect: Rect, texels: [usize; 2]) -> Option<[i32; 2]> {
    let from = mapping.to_pixels([rect.x, rect.y]);
    let to = mapping.to_pixels([rect.x + rect.w, rect.y + rect.h]);
    let is_near = |side: f32, whole: f32| (side - whole).abs() < WHOLE_PIXEL_SLACK;
    let is_unscaled = |axis: usize| {
        let length = to[axis] - from[axis];
        is_near(from[axis], from[axis].round()) && is_near(length, texels[axis] as f32)
    };
    let fits = mapping.is_upright() && is_unscaled(0) && is_unscaled(1);
    fits.then(|| from.map(|side| side.round() as i32))
}

fn each_pixel_in(
    clip: &Area,
    mapping: Mapping,
    rect: Rect,
    mut visit: impl FnMut([i32; 2], [f32; 2]),
) {
    let Some(steps) = mapping.points_per_step() else {
        return;
    };
    let half_size = [rect.w / 2.0, rect.h / 2.0];
    let center = [rect.x + half_size[0], rect.y + half_size[1]];
    let Area { across, down } = mapping.area_of(center, half_size).within(clip);
    for y in down {
        for x in across.clone() {
            let at = mapping.point_of([x, y], steps, center);
            let part_of_rect = [0, 1].map(|axis| at[axis] / (2.0 * half_size[axis]) + 0.5);
            if part_of_rect.iter().all(|part| (0.0..1.0).contains(part)) {
                visit([x, y], part_of_rect);
            }
        }
    }
}

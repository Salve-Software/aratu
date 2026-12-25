//! Textures and how they are sampled, and glyphs, which are cut from one.

use aratu_render::AtlasMirror;
use aratu_scene::{GlyphStyle, Rect};

use crate::blend::{self, pack, premultiplied, put};
use crate::canvas::{Area, Canvas};
use crate::mapping::{Mapping, WHOLE_PIXEL_SLACK};

#[derive(Clone, Copy)]
pub(crate) enum Texels<'a> {
    Letters(&'a AtlasMirror),
    Picture { rgba: &'a [u8], size: [u32; 2] },
}

impl<'a> Texels<'a> {
    fn size(&self) -> [u32; 2] {
        match self {
            Self::Letters(atlas) => atlas.size().into(),
            Self::Picture { size, .. } => *size,
        }
    }

    fn row(&self, [x, y]: [u32; 2], width: u32) -> &'a [u8] {
        match self {
            Self::Letters(atlas) => atlas.texels().row([x, y], width),
            Self::Picture { rgba, size } => {
                let first = (y * size[0] + x) as usize * 4;
                &rgba[first..first + width as usize * 4]
            }
        }
    }

    pub(crate) fn sample<const N: usize>(&self, [u, v]: [f32; 2]) -> [f32; N] {
        let [wide, tall] = self.size().map(|side| side as i32 - 1);
        let (left, top) = ((u - 0.5).floor(), (v - 0.5).floor());
        let (across, down) = (u - 0.5 - left, v - 0.5 - top);
        let texel = |right: i32, below: i32| {
            let x = (left as i32 + right).clamp(0, wide);
            let y = (top as i32 + below).clamp(0, tall);
            self.row([x as u32, y as u32], 1)
        };
        let corners = [texel(0, 0), texel(1, 0), texel(0, 1), texel(1, 1)];
        std::array::from_fn(|channel| {
            let [a, b, c, d] = corners.map(|texel| f32::from(texel[channel]));
            let (above, below) = (a + (b - a) * across, c + (d - c) * across);
            (above + (below - above) * down) / 255.0
        })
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
    let rect = mapping.stretched(rect);
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let color = premultiplied(style.color, mapping.opacity);
    let [x, y, width, height] = style.atlas.map(u32::from);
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
        let [from, below] = [across.start - left, row - top].map(|side| side as u32);
        let levels = atlas.row([x + from, y + below], across.len() as u32);
        blend::fill_masked(canvas.row(row, &across), levels.iter(), pack(color));
    }
}

fn first_pixel_if_unscaled(mapping: Mapping, rect: Rect, texels: [u32; 2]) -> Option<[i32; 2]> {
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

pub(crate) fn each_pixel_in(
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
    let Area { across, down } = mapping.pixels_centered_in(center, half_size).within(clip);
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

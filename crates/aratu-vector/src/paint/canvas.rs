//! A rectangle of premultiplied RGBA pixels.

use std::ops::Range;

use super::colors::ColorRows;
use crate::bounds::{Bounds, intersection, pixel_box};
use crate::raster::Mask;
use crate::{Affine, Shader};

const BLOCK: usize = 16;

pub(super) enum Brush<'a> {
    Solid([u8; 3]),
    Shader(&'a Shader, Affine),
}

#[derive(Clone, Debug)]
pub(super) struct Canvas {
    pub corner: [i32; 2],
    pub width: usize,
    pub height: usize,
    pub bytes: Vec<u8>,
}

impl Canvas {
    pub(super) fn new(area: Bounds) -> Self {
        let (corner, _) = pixel_box(area);
        let [width, height] = Self::size(area);
        Self {
            corner: corner.map(|side| side as i32),
            width,
            height,
            bytes: vec![0; 4 * width * height],
        }
    }

    pub(super) fn texels(&self) -> &[[u8; 4]] {
        self.bytes.as_chunks().0
    }

    fn texels_mut(&mut self) -> &mut [[u8; 4]] {
        self.bytes.as_chunks_mut().0
    }

    pub(super) fn size(area: Bounds) -> [usize; 2] {
        let (_, size) = pixel_box(area);
        size.map(|side| side as usize)
    }

    pub(super) fn bounds(&self) -> Bounds {
        let low = self.corner.map(|side| side as f32);
        let size = [self.width, self.height].map(|side| side as f32);
        [low, [low[0] + size[0], low[1] + size[1]]]
    }

    pub(super) fn alpha(&self) -> impl Iterator<Item = u8> {
        self.texels().iter().map(|[.., alpha]| *alpha)
    }

    pub(super) fn luminance(&self) -> impl Iterator<Item = u8> {
        self.texels().iter().map(|texel| {
            let [red, green, blue, _] = texel.map(u16::from);
            ((54 * red + 183 * green + 19 * blue + 128) >> 8) as u8
        })
    }

    pub(super) fn fill(&mut self, mask: &Mask, brush: &Brush) {
        let covers = mask.texels.chunks_exact(mask.width as usize);
        let rows = covers.zip(self.rows([mask.left, mask.top], mask.width as usize));
        match brush {
            Brush::Solid(color) => {
                rows.for_each(|(covers, below)| blend_solid(below, *color, covers));
            }
            Brush::Shader(shader, back) => {
                let mut colors = ColorRows::new(shader, *back, mask);
                for (row, (covers, below)) in (mask.top..).zip(rows) {
                    blend_row(below, colors.at(row), covers);
                }
            }
        }
    }

    pub(super) fn blend(&mut self, layer: &Self, opacity: f32) {
        let above = layer.bytes.chunks_exact(4 * layer.width);
        self.blend_rows(layer.corner, layer.width, above, opacity);
    }

    pub(super) fn blend_rows<'t>(
        &mut self,
        corner: [i32; 2],
        width: usize,
        above: impl Iterator<Item = &'t [u8]>,
        opacity: f32,
    ) {
        let opacity = (opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        for (above, below) in above.zip(self.rows(corner, width)) {
            for (above, below) in above.as_chunks::<4>().0.iter().zip(below) {
                let above = above.map(|channel| share(channel, opacity));
                let keep = 255 - above[3];
                for (above, below) in above.into_iter().zip(below) {
                    *below = above.saturating_add(share(*below, keep));
                }
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.bytes.fill(0);
    }

    pub(super) fn clear_in(&mut self, area: Bounds) {
        let (corner, _) = pixel_box(area);
        let [width, height] = Self::size(area);
        let rows = self.rows(corner.map(|side| side as i32), width);
        rows.take(height).for_each(|row| row.fill([0; 4]));
    }

    pub(super) fn moved_to(mut self, area: Bounds) -> Self {
        if self.bounds() == area {
            return self;
        }
        let mut moved = Self::new(area);
        if let Some(shared) = intersection(self.bounds(), area) {
            let (corner, _) = pixel_box(shared);
            let [width, height] = Self::size(shared);
            let corner = corner.map(|side| side as i32);
            let rows = moved.rows(corner, width).zip(self.rows(corner, width));
            for (to, from) in rows.take(height) {
                to.copy_from_slice(from);
            }
        }
        moved
    }

    pub(super) fn keep(&mut self, mask: &Mask) {
        let left = (mask.left - self.corner[0]) as usize;
        let top = (mask.top - self.corner[1]) as usize;
        let right = left + mask.width as usize;
        let width = self.width;
        for (row, texels) in self.texels_mut().chunks_exact_mut(width).enumerate() {
            let mut rows = mask.texels.chunks_exact(mask.width as usize);
            let Some(covers) = row.checked_sub(top).and_then(|row| rows.nth(row)) else {
                texels.fill([0; 4]);
                continue;
            };
            texels[..left].fill([0; 4]);
            texels[right..].fill([0; 4]);
            for (texel, cover) in texels[left..].iter_mut().zip(covers) {
                *texel = texel.map(|channel| share(channel, *cover));
            }
        }
    }

    pub(super) fn cut_out(&mut self, mask: &Mask) {
        let width = mask.width as usize;
        let rows = self.rows([mask.left, mask.top], width);
        for (texels, covers) in rows.zip(mask.texels.chunks_exact(width)) {
            for (texel, cover) in texels.iter_mut().zip(covers) {
                *texel = texel.map(|channel| share(channel, 255 - *cover));
            }
        }
    }

    fn rows(
        &mut self,
        corner: [i32; 2],
        width: usize,
    ) -> impl Iterator<Item = &mut [[u8; 4]]> + use<'_> {
        let [left, top] = [0, 1].map(|side| (corner[side] - self.corner[side]) as usize);
        let across = self.width;
        let rows = self.texels_mut().chunks_exact_mut(across).skip(top);
        rows.map(move |row| &mut row[left..][..width])
    }
}

pub(super) fn share(value: u8, of: u8) -> u8 {
    let sum = u16::from(value) * u16::from(of) + 128;
    ((sum + (sum >> 8)) >> 8) as u8
}

// A thin line covers little of the box around it.
fn covered_blocks(covers: &[u8]) -> impl Iterator<Item = Range<usize>> {
    let blocks = covers.chunks(BLOCK).enumerate();
    let covered = blocks.filter(|(_, block)| match <&[u8; BLOCK]>::try_from(*block) {
        Ok(whole) => *whole != [0; BLOCK],
        Err(_) => true,
    });
    covered.map(|(at, block)| at * BLOCK..at * BLOCK + block.len())
}

fn blend_solid(row: &mut [[u8; 4]], [red, green, blue]: [u8; 3], covers: &[u8]) {
    let color = [red, green, blue, 255].map(u16::from);
    for block in covered_blocks(covers) {
        for (below, cover) in row[block.clone()].iter_mut().zip(&covers[block]) {
            let cover = u16::from(*cover);
            for (below, color) in below.iter_mut().zip(color) {
                let sum = color * cover + u16::from(*below) * (255 - cover) + 128;
                *below = ((sum + (sum >> 8)) >> 8) as u8;
            }
        }
    }
}

fn blend_row(row: &mut [[u8; 4]], colors: &[[u8; 4]], covers: &[u8]) {
    for block in covered_blocks(covers) {
        let above = colors[block.clone()].iter().zip(&covers[block.clone()]);
        for (below, (color, cover)) in row[block].iter_mut().zip(above) {
            let above = color.map(|channel| share(channel, *cover));
            let keep = 255 - above[3];
            for (below, above) in below.iter_mut().zip(above) {
                *below = above + share(*below, keep);
            }
        }
    }
}

//! Gradients with a row of their own in an image, whose colors are looked up and not worked out.

use aratu_scene::RampRow;

use crate::blend::{fill_each, scaled};
use crate::mapping::Mapping;

// Colors are looked up one by one, but blended many at a time.
const AT_ONCE: usize = 64;

// Places are those of the colors: the one at the middle of the box, and how it changes in a pixel.
#[derive(Clone, Copy)]
pub(crate) struct Ramp<'a> {
    colors: &'a [u32],
    middle: f32,
    pub(crate) change_per_pixel: [f32; 2],
    opacity: u32,
    is_opaque: bool,
}

impl<'a> Ramp<'a> {
    pub(crate) fn new(row: RampRow<'a>, size: [f32; 2], mapping: Mapping) -> Option<Self> {
        let colors: &[u32] = bytemuck::try_cast_slice(row.colors()).ok()?;
        let along = row.along(size);
        let last = colors.len() as f32 - 1.0;
        let [width, height] = mapping.evened(size);
        let in_a_pixel = |change: f32, side: f32| change * last / side * mapping.points_per_pixel;
        let opacity = mapping.opacity.clamp(0.0, 1.0);
        Some(Self {
            colors,
            middle: along.at([0.5, 0.5]) * last,
            change_per_pixel: [
                in_a_pixel(along.across, width),
                in_a_pixel(along.down, height),
            ],
            opacity: (opacity * 255.0 + 0.5) as u32,
            is_opaque: opacity >= 1.0 && row.is_opaque(),
        })
    }

    fn place(&self, [x, y]: [f32; 2]) -> f32 {
        let [across, down] = self.change_per_pixel;
        self.middle + x * across + y * down
    }

    fn color(&self, place: f32) -> u32 {
        let at = (place + 0.5).max(0.0) as usize;
        self.colors[at.min(self.colors.len() - 1)]
    }

    pub(crate) fn color_at(&self, from_middle: [f32; 2]) -> u32 {
        scaled(self.color(self.place(from_middle)), self.opacity)
    }

    pub(crate) fn blend_row(&self, row: &mut [u32], first: [f32; 2], coverage: f32) {
        let (start, step) = (self.place(first), self.change_per_pixel[0]);
        let is_whole = self.is_opaque && coverage >= 1.0;
        let level = scaled(self.opacity, (coverage * 255.0 + 0.5) as u32);
        let mut colors = [0; AT_ONCE];
        for (part, pixels) in row.chunks_mut(AT_ONCE).enumerate() {
            let first = part * AT_ONCE;
            for (at, color) in (first..).zip(&mut colors[..pixels.len()]) {
                *color = self.color(start + step * at as f32);
            }
            if is_whole {
                pixels.copy_from_slice(&colors[..pixels.len()]);
            } else {
                fill_each(pixels, &colors.map(|color| scaled(color, level)));
            }
        }
    }
}

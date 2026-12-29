//! A picture as what a shape is filled with.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{Color, Point};

// Only `Picture::new` changes it, so the linker finds it false in an app that fills nothing with a picture,
// and leaves out what reads one.
static ARE_ANY: AtomicBool = AtomicBool::new(false);

/// Rows of premultiplied RGBA, with a unit for each texel, which are smooth in between.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    size: [u32; 2],
    texels: Arc<Vec<u8>>,
}

impl Picture {
    pub fn new(size: [u32; 2], texels: Arc<Vec<u8>>) -> Self {
        ARE_ANY.store(true, Ordering::Relaxed);
        Self { size, texels }
    }

    pub(crate) fn color_at(&self, at: Point) -> Color {
        if !ARE_ANY.load(Ordering::Relaxed) {
            return [0.0; 4];
        }
        let sides = [0, 1].map(|axis| {
            let last = self.size[axis] as f32 - 1.0;
            let from_center = (at[axis] - 0.5).clamp(0.0, last.max(0.0));
            let first = from_center as usize;
            (first, (first + 1).min(last as usize), from_center.fract())
        });
        let [(left, right, across), (top, bottom, down)] = sides;
        let rows = [top, bottom].map(|y| (self.texel(left, y), self.texel(right, y)));
        std::array::from_fn(|channel| {
            let mix = |from: f32, to: f32, part: f32| from + (to - from) * part;
            let [over, under] = rows.map(|(one, other)| mix(one[channel], other[channel], across));
            mix(over, under, down) / 255.0
        })
    }

    fn texel(&self, x: usize, y: usize) -> [f32; 4] {
        let at = (y * self.size[0] as usize + x) * 4;
        let texel = self.texels.get(at..at + 4);
        std::array::from_fn(|channel| texel.map_or(0.0, |texel| f32::from(texel[channel])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_has_its_colors_in_the_middle_of_each_texel() {
        let texels = Arc::new([[255, 0, 0, 255], [0, 0, 255, 255]].concat());
        let picture = Picture::new([2, 1], texels);
        assert_eq!(picture.color_at([0.5, 0.5]), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(picture.color_at([1.0, 0.1]), [0.5, 0.0, 0.5, 1.0]);
        assert_eq!(picture.color_at([9.0, -9.0]), [0.0, 0.0, 1.0, 1.0]);
    }
}

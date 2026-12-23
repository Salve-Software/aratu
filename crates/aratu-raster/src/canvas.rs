//! The memory that is drawn into.

use std::ops::Range;

/// Rows of RGBA pixels with premultiplied alpha, red in the lowest byte.
pub trait Surface {
    /// Returns the width and the height, in pixels.
    fn size(&self) -> (u32, u32);

    /// Returns how many pixels there are from the start of a row to the start of the next.
    fn stride(&self) -> usize;

    fn pixels(&mut self) -> &mut [u32];
}

/// A surface of its own memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

impl Bitmap {
    /// Creates a transparent one.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width as usize * height as usize],
        }
    }

    /// Returns the RGBA bytes, top to bottom.
    pub fn as_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.pixels)
    }
}

impl Surface for Bitmap {
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn stride(&self) -> usize {
        self.width as usize
    }

    fn pixels(&mut self) -> &mut [u32] {
        &mut self.pixels
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) across: Range<i32>,
    pub(crate) down: Range<i32>,
}

impl Area {
    pub(crate) const EMPTY: Self = Self {
        across: 0..0,
        down: 0..0,
    };

    pub(crate) fn of([x, y, width, height]: [u32; 4]) -> Self {
        let [x, y, width, height] = [x, y, width, height].map(|side| side as i32);
        Self {
            across: x..x + width,
            down: y..y + height,
        }
    }

    pub(crate) fn within(&self, other: &Self) -> Self {
        let across = cut(&self.across, &other.across);
        let down = if across.is_empty() {
            0..0
        } else {
            cut(&self.down, &other.down)
        };
        Self { across, down }
    }
}

pub(crate) fn cut(range: &Range<i32>, by: &Range<i32>) -> Range<i32> {
    let [start, end] = [range.start, range.end].map(|end| end.clamp(by.start, by.end));
    start..end.max(start)
}

pub(crate) struct Canvas<'a> {
    pixels: &'a mut [u32],
    stride: usize,
}

impl<'a> Canvas<'a> {
    pub(crate) fn new(surface: &'a mut impl Surface) -> Self {
        let stride = surface.stride();
        let pixels = surface.pixels();
        Self { pixels, stride }
    }

    pub(crate) fn fill(&mut self, area: &Area, color: u32) {
        for y in area.down.clone() {
            self.row(y, &area.across).fill(color);
        }
    }

    pub(crate) fn row(&mut self, y: i32, across: &Range<i32>) -> &mut [u32] {
        let start = y as usize * self.stride;
        &mut self.pixels[start + across.start as usize..start + across.end as usize]
    }
}

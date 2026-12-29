//! The memory that is drawn into.

use std::ops::Range;

use aratu_scene::Image;

use crate::blend::{scaled, texel_over};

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

/// A surface that becomes an image, which takes its memory.
#[derive(Clone, Debug)]
pub struct Paper {
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

impl Paper {
    /// Creates a transparent one. No side is shorter than a pixel.
    pub fn new(width: u32, height: u32) -> Self {
        let [width, height] = [width, height].map(|side| side.max(1));
        Self {
            width,
            height,
            bytes: vec![0; width as usize * height as usize * 4],
        }
    }

    pub fn into_image(self) -> Image {
        let image = Image::new(self.width, self.height, self.bytes);
        image.expect("four bytes for each pixel")
    }
}

impl Surface for Paper {
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn stride(&self) -> usize {
        self.width as usize
    }

    // An allocator gives what is as large as a pixel at an address for one.
    fn pixels(&mut self) -> &mut [u32] {
        bytemuck::cast_slice_mut(&mut self.bytes)
    }
}

/// An area of pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    pub across: Range<i32>,
    pub down: Range<i32>,
}

impl Area {
    pub const EMPTY: Self = Self {
        across: 0..0,
        down: 0..0,
    };

    pub fn new([x, y]: [i32; 2], [width, height]: [u32; 2]) -> Self {
        Self {
            across: x..x + width as i32,
            down: y..y + height as i32,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.across.is_empty() || self.down.is_empty()
    }

    /// Returns its first pixel.
    pub fn origin(&self) -> [i32; 2] {
        [self.across.start, self.down.start]
    }

    pub fn size(&self) -> [u32; 2] {
        [self.across.len() as u32, self.down.len() as u32]
    }

    pub fn pixels(&self) -> u64 {
        self.across.len() as u64 * self.down.len() as u64
    }

    /// Returns the part of it that is in another.
    pub fn within(&self, other: &Self) -> Self {
        let across = cut(&self.across, &other.across);
        let down = cut(&self.down, &other.down);
        if across.is_empty() || down.is_empty() {
            Self::EMPTY
        } else {
            Self { across, down }
        }
    }

    /// Returns whether all of another is in it.
    pub fn has(&self, other: &Self) -> bool {
        let holds =
            |own: &Range<i32>, other: &Range<i32>| own.start <= other.start && other.end <= own.end;
        other.is_empty() || (holds(&self.across, &other.across) && holds(&self.down, &other.down))
    }

    /// Returns the smallest area with both in it.
    pub fn around(&self, other: &Self) -> Self {
        if self.is_empty() {
            return other.clone();
        }
        if other.is_empty() {
            return self.clone();
        }
        let join = |one: &Range<i32>, other: &Range<i32>| {
            one.start.min(other.start)..one.end.max(other.end)
        };
        Self {
            across: join(&self.across, &other.across),
            down: join(&self.down, &other.down),
        }
    }

    /// Returns the parts of it that are not in another: above, below, and at the sides.
    pub fn outside(&self, other: &Self) -> [Self; 4] {
        let inside = self.within(other);
        if inside.is_empty() {
            return [self.clone(), Self::EMPTY, Self::EMPTY, Self::EMPTY];
        }
        let rows = |down| Self {
            across: self.across.clone(),
            down,
        };
        let columns = |across| Self {
            across,
            down: inside.down.clone(),
        };
        [
            rows(self.down.start..inside.down.start),
            rows(inside.down.end..self.down.end),
            columns(self.across.start..inside.across.start),
            columns(inside.across.end..self.across.end),
        ]
    }

    pub(crate) fn wider_by_a_pixel(self) -> Self {
        let wider = |range: Range<i32>| range.start - 1..range.end + 1;
        Self {
            across: wider(self.across),
            down: wider(self.down),
        }
    }

    pub fn moved(&self, [x, y]: [i32; 2]) -> Self {
        Self {
            across: self.across.start + x..self.across.end + x,
            down: self.down.start + y..self.down.end + y,
        }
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
        Self::from_rows(surface.pixels(), stride)
    }

    pub(crate) fn from_rows(pixels: &'a mut [u32], stride: usize) -> Self {
        Self { pixels, stride }
    }

    pub(crate) fn fill(&mut self, area: &Area, color: u32) {
        for y in area.down.clone() {
            self.row(y, &area.across).fill(color);
        }
    }

    pub(crate) fn draw(&mut self, area: &Area, pixels: &[u32], opacity: f32) {
        let opacity = (opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
        let rows = pixels.chunks_exact(area.across.len());
        for (y, row) in area.down.clone().zip(rows) {
            for (pixel, color) in self.row(y, &area.across).iter_mut().zip(row) {
                *pixel = texel_over(*pixel, scaled(*color, opacity));
            }
        }
    }

    pub(crate) fn row(&mut self, y: i32, across: &Range<i32>) -> &mut [u32] {
        let start = y as usize * self.stride;
        &mut self.pixels[start + across.start as usize..start + across.end as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blend::packed;

    #[test]
    fn a_drawing_with_more_color_than_alpha_adds_up_to_white_at_most() {
        let mut below = Bitmap::new(2, 1);
        below.pixels.fill(packed([200, 0, 0, 255]));
        let area = Area::new([0, 0], [2, 1]);
        let bright = packed([250, 0, 250, 40]);
        Canvas::new(&mut below).draw(&area, &[bright, 0], 0.9);
        let [r, g, b, a] = below.pixels[0].to_le_bytes();
        assert_eq!([r, g, a], [255, 0, 255]);
        assert!((220..230).contains(&b), "{b}");
        assert_eq!(below.pixels[1], packed([200, 0, 0, 255]));
    }
}

//! The coverage of the letters, in bands of rows that a copy shares.

use std::iter::repeat_n;
use std::ops::Range;
use std::sync::Arc;

use crate::Atlas;

const BAND_ROWS: u32 = 64;
// Two regions are sent as one if they are this near, for each has work of its own.
const TEXELS_FOR_A_REGION: u64 = 4_096;

/// A region of a texture, in texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TexelRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl TexelRegion {
    /// Returns the region around this one and another.
    pub fn around(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }

    pub(crate) fn is_near(self, other: Self) -> bool {
        let texels = |region: Self| u64::from(region.width) * u64::from(region.height);
        texels(self.around(other)) <= texels(self) + texels(other) + TEXELS_FOR_A_REGION
    }

    /// Whether the region is all in a texture of this size.
    pub fn is_within(self, [width, height]: [u32; 2]) -> bool {
        let is_inside = |start: u32, length: u32, side: u32| {
            start.checked_add(length).is_some_and(|end| end <= side)
        };
        is_inside(self.x, self.width, width) && is_inside(self.y, self.height, height)
    }
}

impl From<[u16; 4]> for TexelRegion {
    fn from(region: [u16; 4]) -> Self {
        let [x, y, width, height] = region.map(u32::from);
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

static NO_COVERAGE: [u8; Atlas::LARGEST as usize] = [0; Atlas::LARGEST as usize];

/// The texels of an atlas, one byte each. A copy shares them, also with another thread, until the
/// atlas writes in the same band of rows.
#[derive(Clone, Default)]
pub struct AtlasTexels {
    width: u32,
    bands: Vec<Arc<[u8]>>,
}

impl AtlasTexels {
    pub(crate) fn new(width: u32) -> Self {
        Self {
            width,
            bands: Vec::new(),
        }
    }

    /// Returns how many rows there are. Those past them have no coverage.
    pub fn height(&self) -> u32 {
        self.bands.len() as u32 * BAND_ROWS
    }

    /// Returns `width` texels of a row.
    pub fn row(&self, [x, y]: [u32; 2], width: u32) -> &[u8] {
        let band = self.bands.get((y / BAND_ROWS) as usize);
        band.map_or(&NO_COVERAGE[..width as usize], |band| {
            &band[(y % BAND_ROWS * self.width + x) as usize..][..width as usize]
        })
    }

    /// Iterates over the rows of a region.
    pub fn rows(&self, region: TexelRegion) -> impl Iterator<Item = &[u8]> {
        let TexelRegion {
            x,
            y,
            width,
            height,
        } = region;
        (y..y + height).map(move |y| self.row([x, y], width))
    }

    /// Returns the rows that may be other than in `before`, an earlier copy.
    pub fn rows_since(&self, before: &Self) -> Range<u32> {
        let is_other = |band: &usize| {
            let bands = self.bands.get(*band).zip(before.bands.get(*band));
            !bands.is_some_and(|(now, then)| Arc::ptr_eq(now, then))
        };
        let bands = 0..self.bands.len().max(before.bands.len());
        let mut others = bands.filter(is_other).map(|band| band as u32 * BAND_ROWS);
        let first = others.next();
        let last = others.next_back().or(first);
        first
            .zip(last)
            .map_or(0..0, |(first, last)| first..last + BAND_ROWS)
    }

    pub(crate) fn row_mut(&mut self, [x, y]: [u32; 2], width: u32) -> &mut [u8] {
        let band = (y / BAND_ROWS) as usize;
        let texels = (self.width * BAND_ROWS) as usize;
        while self.bands.len() <= band {
            self.bands.push(repeat_n(0, texels).collect());
        }
        let band = Arc::make_mut(&mut self.bands[band]);
        &mut band[(y % BAND_ROWS * self.width + x) as usize..][..width as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_shares_every_band_but_the_one_written_after_it() {
        let mut texels = AtlasTexels::new(8);
        texels.row_mut([0, 0], 8).fill(1);
        texels.row_mut([0, BAND_ROWS], 8).fill(2);
        let copy = texels.clone();

        texels.row_mut([2, BAND_ROWS], 3).fill(9);

        assert_eq!(texels.row([0, BAND_ROWS], 8), [2, 2, 9, 9, 9, 2, 2, 2]);
        assert_eq!(copy.row([0, BAND_ROWS], 8), [2; 8], "as it was copied");
        let is_shared = |band: usize| Arc::ptr_eq(&texels.bands[band], &copy.bands[band]);
        assert_eq!([0, 1].map(is_shared), [true, false]);
    }

    #[test]
    fn the_rows_since_a_copy_are_those_from_the_first_written_to_the_last() {
        let mut texels = AtlasTexels::new(8);
        texels.row_mut([0, 3 * BAND_ROWS], 8).fill(1);
        let copy = texels.clone();
        assert!(texels.rows_since(&copy).is_empty());
        texels.row_mut([0, BAND_ROWS + 5], 8).fill(2);
        assert_eq!(texels.rows_since(&copy), BAND_ROWS..2 * BAND_ROWS);
        texels.row_mut([0, 4 * BAND_ROWS], 8).fill(3);
        assert_eq!(texels.rows_since(&copy), BAND_ROWS..5 * BAND_ROWS);
        assert_eq!(copy.rows_since(&texels), BAND_ROWS..5 * BAND_ROWS);
        assert_eq!(copy.rows_since(&AtlasTexels::new(8)), 0..4 * BAND_ROWS);
    }

    #[test]
    fn a_band_is_written_in_place_once_no_copy_is_left() {
        let mut texels = AtlasTexels::new(8);
        texels.row_mut([0, 0], 8).fill(1);
        let copy = texels.clone();
        drop(copy);
        let before = texels.row([0, 0], 8).as_ptr();
        texels.row_mut([0, 1], 8).fill(2);
        assert_eq!(texels.row([0, 0], 8).as_ptr(), before);
    }

    #[test]
    fn rows_that_were_never_written_have_no_coverage_and_no_memory() {
        let mut texels = AtlasTexels::new(8);
        texels.row_mut([0, BAND_ROWS + 1], 8).fill(5);
        assert_eq!(texels.height(), 2 * BAND_ROWS);
        let region = TexelRegion {
            x: 1,
            y: 2 * BAND_ROWS - 1,
            width: 7,
            height: 3,
        };
        assert!(texels.rows(region).all(|row| row == [0; 7]));
        assert_eq!(texels.rows(region).count(), 3);
    }
}

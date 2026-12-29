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

    /// Returns the parts of the region that no other one has.
    pub fn outside_of(self, others: &[Self]) -> Vec<Self> {
        let whole = vec![self];
        others.iter().fold(whole, |parts, other| {
            let parts = parts.into_iter();
            parts.flat_map(|part| part.cut_by(*other)).collect()
        })
    }

    fn cut_by(self, other: Self) -> impl Iterator<Item = Self> {
        let [across, down] = [
            [self.x, self.x + self.width],
            [self.y, self.y + self.height],
        ];
        let within = |[from, to]: [u32; 2], start: u32, length: u32| {
            [start.clamp(from, to), (start + length).clamp(from, to)]
        };
        let [left, right] = within(across, other.x, other.width);
        let [top, bottom] = within(down, other.y, other.height);
        let part = |[x, to_x]: [u32; 2], [y, to_y]: [u32; 2]| Self {
            x,
            y,
            width: to_x - x,
            height: to_y - y,
        };
        let is_apart = left == right || top == bottom;
        let around = [
            part(across, [down[0], top]),
            part([across[0], left], [top, bottom]),
            part([right, across[1]], [top, bottom]),
            part(across, [bottom, down[1]]),
        ];
        let parts = if is_apart {
            [Some(self), None, None, None]
        } else {
            around.map(|part| (part.width > 0 && part.height > 0).then_some(part))
        };
        parts.into_iter().flatten()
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

    pub(crate) fn write<'a>(
        &mut self,
        region: TexelRegion,
        mut rows: impl Iterator<Item = &'a [u8]>,
    ) {
        let across = self.width as usize;
        let (left, width) = (region.x as usize, region.width as usize);
        let (mut y, end) = (region.y, region.y + region.height);
        while y < end {
            let next_band = (y / BAND_ROWS + 1) * BAND_ROWS;
            let first = (y % BAND_ROWS) as usize;
            let band = self.band_mut(y / BAND_ROWS).chunks_exact_mut(across);
            for (texels, row) in band.skip(first).zip(&mut rows) {
                texels[left..][..width].copy_from_slice(row);
            }
            y = next_band;
        }
    }

    fn band_mut(&mut self, band: u32) -> &mut [u8] {
        let texels = (self.width * BAND_ROWS) as usize;
        while self.bands.len() <= band as usize {
            self.bands.push(repeat_n(0, texels).collect());
        }
        Arc::make_mut(&mut self.bands[band as usize])
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::*;

    fn fill_row(texels: &mut AtlasTexels, [x, y]: [u32; 2], width: u32, level: u8) {
        let region = TexelRegion {
            x,
            y,
            width,
            height: 1,
        };
        texels.write(region, iter::once(&vec![level; width as usize][..]));
    }

    #[test]
    fn the_parts_outside_of_others_are_those_that_none_of_them_has() {
        let whole = TexelRegion::from([2, 3, 9, 8]);
        let texels = |regions: &[TexelRegion]| {
            let mut all = Vec::new();
            for region in regions {
                let rows = region.y..region.y + region.height;
                let row = region.x..region.x + region.width;
                all.extend(rows.flat_map(|y| row.clone().map(move |x| [x, y])));
            }
            all.sort_unstable();
            all
        };
        for others in [
            vec![],
            vec![[2, 3, 9, 8]],
            vec![[0, 0, 40, 40]],
            vec![[4, 5, 2, 2]],
            vec![[0, 0, 4, 40], [9, 9, 1, 1]],
            vec![[11, 3, 5, 5], [2, 11, 9, 1]],
            vec![[3, 0, 2, 30], [0, 6, 30, 2], [6, 4, 9, 1]],
        ] {
            let others: Vec<_> = others.into_iter().map(TexelRegion::from).collect();
            let covered = texels(&others);
            let mut expected = texels(&[whole]);
            expected.retain(|texel| !covered.contains(texel));
            assert_eq!(texels(&whole.outside_of(&others)), expected, "{others:?}");
        }
    }

    #[test]
    fn what_goes_from_one_band_into_the_next_is_whole() {
        let mut texels = AtlasTexels::new(8);
        let region = TexelRegion {
            x: 3,
            y: BAND_ROWS - 2,
            width: 2,
            height: BAND_ROWS + 3,
        };
        let coverage: Vec<u8> = (0..region.height * 2).map(|at| at as u8 + 1).collect();
        texels.write(region, coverage.chunks(2));
        let rows: Vec<u8> = texels.rows(region).flatten().copied().collect();
        assert_eq!(rows, coverage);
        let whole = (0..texels.height()).flat_map(|y| texels.row([0, y], 8));
        let covered = whole.filter(|level| **level != 0).count();
        assert_eq!(covered, coverage.len(), "and nothing beside it");
    }

    #[test]
    fn a_copy_shares_every_band_but_the_one_written_after_it() {
        let mut texels = AtlasTexels::new(8);
        fill_row(&mut texels, [0, 0], 8, 1);
        fill_row(&mut texels, [0, BAND_ROWS], 8, 2);
        let copy = texels.clone();

        fill_row(&mut texels, [2, BAND_ROWS], 3, 9);

        assert_eq!(texels.row([0, BAND_ROWS], 8), [2, 2, 9, 9, 9, 2, 2, 2]);
        assert_eq!(copy.row([0, BAND_ROWS], 8), [2; 8], "as it was copied");
        let is_shared = |band: usize| Arc::ptr_eq(&texels.bands[band], &copy.bands[band]);
        assert_eq!([0, 1].map(is_shared), [true, false]);
    }

    #[test]
    fn the_rows_since_a_copy_are_those_from_the_first_written_to_the_last() {
        let mut texels = AtlasTexels::new(8);
        fill_row(&mut texels, [0, 3 * BAND_ROWS], 8, 1);
        let copy = texels.clone();
        assert!(texels.rows_since(&copy).is_empty());
        fill_row(&mut texels, [0, BAND_ROWS + 5], 8, 2);
        assert_eq!(texels.rows_since(&copy), BAND_ROWS..2 * BAND_ROWS);
        fill_row(&mut texels, [0, 4 * BAND_ROWS], 8, 3);
        assert_eq!(texels.rows_since(&copy), BAND_ROWS..5 * BAND_ROWS);
        assert_eq!(copy.rows_since(&texels), BAND_ROWS..5 * BAND_ROWS);
        assert_eq!(copy.rows_since(&AtlasTexels::new(8)), 0..4 * BAND_ROWS);
    }

    #[test]
    fn a_band_is_written_in_place_once_no_copy_is_left() {
        let mut texels = AtlasTexels::new(8);
        fill_row(&mut texels, [0, 0], 8, 1);
        let copy = texels.clone();
        drop(copy);
        let before = texels.row([0, 0], 8).as_ptr();
        fill_row(&mut texels, [0, 1], 8, 2);
        assert_eq!(texels.row([0, 0], 8).as_ptr(), before);
    }

    #[test]
    fn rows_that_were_never_written_have_no_coverage_and_no_memory() {
        let mut texels = AtlasTexels::new(8);
        fill_row(&mut texels, [0, BAND_ROWS + 1], 8, 5);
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

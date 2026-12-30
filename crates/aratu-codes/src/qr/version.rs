//! The forty sizes of a code, and how each is laid out.

use super::QrGrid;

pub(crate) const LAST: usize = 40;
const FORMAT_MASK: u32 = 0x5412;
const FORMAT_DIVISOR: u32 = 0x537;
const VERSION_DIVISOR: u32 = 0x1f25;
const MOST_WRONG_BITS: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    Low,
    Medium,
    Quartile,
    High,
}

pub(crate) const LEVELS: [Level; 4] = [Level::Low, Level::Medium, Level::Quartile, Level::High];

#[rustfmt::skip]
const PARITY_IN_BLOCK: [[u8; LAST]; 4] = [
    [7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28,
     28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26,
     26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28],
    [13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30,
     28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28,
     30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
];

#[rustfmt::skip]
const BLOCKS: [[u8; LAST]; 4] = [
    [1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8,
     8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25],
    [1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16,
     17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49],
    [1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20,
     23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68],
    [1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25,
     25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) blocks: usize,
    pub(crate) parity: usize,
    pub(crate) codewords: usize,
}

impl Layout {
    pub(crate) fn of(version: usize, level: Level) -> Self {
        let table = level as usize;
        Self {
            blocks: BLOCKS[table][version - 1].into(),
            parity: PARITY_IN_BLOCK[table][version - 1].into(),
            codewords: data_bits(version) / 8,
        }
    }

    pub(crate) fn data(self) -> usize {
        self.codewords - self.blocks * self.parity
    }

    pub(crate) fn data_in_block(self, block: usize) -> usize {
        let longer = self.codewords % self.blocks;
        let is_longer = block >= self.blocks - longer;
        self.codewords / self.blocks - self.parity + usize::from(is_longer)
    }
}

pub(crate) fn size_of(version: usize) -> usize {
    version * 4 + 17
}

fn data_bits(version: usize) -> usize {
    let all = (16 * version + 128) * version + 64;
    if version == 1 {
        return all;
    }
    let alignments = version / 7 + 2;
    let version_bits = if version < 7 { 0 } else { 36 };
    all - (25 * alignments - 10) * alignments + 55 - version_bits
}

fn alignment_coordinates(version: usize) -> Vec<usize> {
    if version == 1 {
        return Vec::new();
    }
    let count = version / 7 + 2;
    let step = if version == 32 {
        26
    } else {
        (version * 4 + count * 2 + 1) / (count * 2 - 2) * 2
    };
    let last = size_of(version) - 7;
    let from_the_end = (0..count - 1).map(|at| last - at * step);
    let mut coordinates: Vec<usize> = from_the_end.chain([6]).collect();
    coordinates.reverse();
    coordinates
}

pub(crate) fn function_modules(version: usize) -> QrGrid {
    let size = size_of(version);
    let mut grid = QrGrid::empty(size);
    grid.fill([0, 0], [9, 9]);
    grid.fill([size - 8, 0], [8, 9]);
    grid.fill([0, size - 8], [9, 8]);
    grid.fill([6, 0], [1, size]);
    grid.fill([0, 6], [size, 1]);
    for [x, y] in alignment_centers(version) {
        grid.fill([x - 2, y - 2], [5, 5]);
    }
    if version >= 7 {
        grid.fill([size - 11, 0], [3, 6]);
        grid.fill([0, size - 11], [6, 3]);
    }
    grid
}

pub(crate) fn alignment_centers(version: usize) -> impl Iterator<Item = [usize; 2]> {
    let coordinates = alignment_coordinates(version);
    let last = coordinates.last().copied().unwrap_or(0);
    let on_finders = [[6, 6], [last, 6], [6, last]];
    let count = coordinates.len();
    let centers =
        (0..count * count).map(move |at| [at % count, at / count].map(|it| coordinates[it]));
    centers.filter(move |center| !on_finders.contains(center))
}

fn with_remainder(value: u32, bits: u32, divisor: u32) -> u32 {
    let shifted = value << bits;
    let rest = (0..32 - bits).rev().fold(shifted, |rest, at| {
        if rest >> (at + bits) & 1 == 1 {
            rest ^ divisor << at
        } else {
            rest
        }
    });
    shifted | rest
}

fn format_bits(level: Level, mask: u32) -> u32 {
    let level = [1, 0, 3, 2][level as usize];
    with_remainder(level << 3 | mask, 10, FORMAT_DIVISOR) ^ FORMAT_MASK
}

fn version_bits(version: usize) -> u32 {
    with_remainder(version as u32, 12, VERSION_DIVISOR)
}

fn format_modules(size: usize) -> impl Iterator<Item = [[usize; 2]; 2]> {
    (0..15).map(move |bit| {
        let first = match bit {
            0..=5 => [8, bit],
            6 => [8, 7],
            7 => [8, 8],
            8 => [7, 8],
            _ => [14 - bit, 8],
        };
        let second = if bit < 8 {
            [size - 1 - bit, 8]
        } else {
            [8, size - 15 + bit]
        };
        [first, second]
    })
}

pub(crate) fn write_format(grid: &mut QrGrid, level: Level, mask: u32) {
    let (size, bits) = (grid.size(), format_bits(level, mask));
    for (bit, copies) in format_modules(size).enumerate() {
        for module in copies {
            grid.set(module, bits >> bit & 1 == 1);
        }
    }
    grid.set([8, size - 8], true);
}

pub(crate) fn read_format(grid: &QrGrid) -> Option<(Level, u32)> {
    let mut read = [0; 2];
    for (bit, copies) in format_modules(grid.size()).enumerate() {
        for (read, module) in read.iter_mut().zip(copies) {
            *read |= u32::from(grid.is_dark(module)) << bit;
        }
    }
    let formats = LEVELS
        .into_iter()
        .flat_map(|level| (0..8).map(move |mask| (level, mask)));
    let wrong_bits = |(level, mask)| {
        let right = format_bits(level, mask);
        read.map(|read| (read ^ right).count_ones())
            .into_iter()
            .min()
    };
    let nearest = formats.min_by_key(|format| wrong_bits(*format))?;
    (wrong_bits(nearest)? <= MOST_WRONG_BITS).then_some(nearest)
}

fn version_modules(size: usize) -> impl Iterator<Item = [[usize; 2]; 2]> {
    (0..18).map(move |bit| {
        let (along, across) = (size - 11 + bit % 3, bit / 3);
        [[along, across], [across, along]]
    })
}

pub(crate) fn write_version(grid: &mut QrGrid, version: usize) {
    if version >= 7 {
        let bits = version_bits(version);
        for (bit, copies) in version_modules(grid.size()).enumerate() {
            for module in copies {
                grid.set(module, bits >> bit & 1 == 1);
            }
        }
    }
}

pub(crate) fn is_masked(mask: u32, [x, y]: [usize; 2]) -> bool {
    let rest = match mask {
        0 => (x + y) % 2,
        1 => y % 2,
        2 => x % 3,
        3 => (x + y) % 3,
        4 => (x / 3 + y / 2) % 2,
        5 => x * y % 2 + x * y % 3,
        6 => (x * y % 2 + x * y % 3) % 2,
        _ => ((x + y) % 2 + x * y % 3) % 2,
    };
    rest == 0
}

pub(crate) fn data_modules(version: usize) -> impl Iterator<Item = [usize; 2]> {
    let reserved = function_modules(version);
    zigzag(size_of(version)).filter(move |module| !reserved.is_dark(*module))
}

// Up and down in columns of two, from the right, and past the vertical timing pattern.
fn zigzag(size: usize) -> impl Iterator<Item = [usize; 2]> {
    let columns = (0..size / 2).map(move |at| {
        let right = size - 1 - at * 2;
        if right > 6 {
            (right, at)
        } else {
            (right - 1, at)
        }
    });
    columns.flat_map(move |(right, at)| {
        (0..size * 2).map(move |step| {
            let row = step / 2;
            let y = if at % 2 == 0 { size - 1 - row } else { row };
            [right - step % 2, y]
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_size_has_the_room_that_the_standard_gives_it() {
        let data = |version| LEVELS.map(|level| Layout::of(version, level).data());
        assert_eq!(data(1), [19, 16, 13, 9]);
        assert_eq!(data(7), [156, 124, 88, 66]);
        assert_eq!(data(25), [1_276, 1_000, 718, 538]);
        assert_eq!(data(40), [2_956, 2_334, 1_666, 1_276]);
        for version in 1..=LAST {
            assert_eq!(
                data_modules(version).count(),
                data_bits(version),
                "version {version}"
            );
            for level in LEVELS {
                let layout = Layout::of(version, level);
                let data = (0..layout.blocks).map(|block| layout.data_in_block(block));
                assert_eq!(data.sum::<usize>(), layout.data());
            }
        }
    }

    #[test]
    fn alignment_patterns_are_where_the_standard_has_them() {
        assert_eq!(alignment_coordinates(2), [6, 18]);
        assert_eq!(alignment_coordinates(7), [6, 22, 38]);
        assert_eq!(alignment_coordinates(14), [6, 26, 46, 66]);
        assert_eq!(alignment_coordinates(32), [6, 34, 60, 86, 112, 138]);
        assert_eq!(alignment_coordinates(36), [6, 24, 50, 76, 102, 128, 154]);
        assert_eq!(alignment_coordinates(40), [6, 30, 58, 86, 114, 142, 170]);
        assert_eq!(alignment_centers(7).count(), 6);
        assert_eq!(alignment_centers(2).collect::<Vec<_>>(), [[18, 18]]);
    }

    #[test]
    fn the_bits_of_formats_and_versions_are_those_of_the_standard() {
        assert_eq!(format_bits(Level::Medium, 5), 0b100_0000_1100_1110);
        assert_eq!(version_bits(7), 0b00_0111_1100_1001_0100);
    }
}

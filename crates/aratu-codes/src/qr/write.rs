use super::QrGrid;
use super::codewords::parity_of;
use super::version::{
    LAST, Layout, Level, alignment_centers, data_modules, is_masked, size_of, write_format,
    write_version,
};

pub(super) const ALPHANUMERIC: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
const PADDING: [u8; 2] = [0xec, 0x11];
const TERMINATOR_BITS: usize = 4;
const QUIET_ZONE: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Numeric,
    Alphanumeric,
    Bytes,
}

impl Mode {
    fn of(text: &str) -> Self {
        if text.bytes().all(|byte| byte.is_ascii_digit()) {
            Self::Numeric
        } else if text.chars().all(|letter| ALPHANUMERIC.contains(letter)) {
            Self::Alphanumeric
        } else {
            Self::Bytes
        }
    }

    fn indicator(self) -> usize {
        [1, 2, 4][self as usize]
    }

    pub(super) fn length_bits(self, version: usize) -> usize {
        let by_version = match self {
            Self::Numeric => [10, 12, 14],
            Self::Alphanumeric => [9, 11, 13],
            Self::Bytes => [8, 16, 16],
        };
        by_version[usize::from(version > 9) + usize::from(version > 26)]
    }

    fn data_bits(self, length: usize) -> usize {
        match self {
            Self::Numeric => length / 3 * 10 + [0, 4, 7][length % 3],
            Self::Alphanumeric => length / 2 * 11 + length % 2 * 6,
            Self::Bytes => length * 8,
        }
    }
}

#[derive(Default)]
struct Bits(Vec<bool>);

impl Bits {
    fn push(&mut self, value: usize, count: usize) {
        self.0
            .extend((0..count).rev().map(|bit| value >> bit & 1 == 1));
    }

    fn into_codewords(self, room: usize) -> Vec<u8> {
        let codeword = |bits: &[bool]| {
            let value = bits
                .iter()
                .fold(0, |value, bit| value << 1 | u8::from(*bit));
            value << (8 - bits.len())
        };
        let mut codewords: Vec<u8> = self.0.chunks(8).map(codeword).collect();
        let padding = PADDING.into_iter().cycle().take(room - codewords.len());
        codewords.extend(padding);
        codewords
    }
}

impl QrGrid {
    /// Returns the code of a text or an address. It is read with 15% of it covered, and with up to 30% where that takes
    /// no larger code. `None` for more than 2,331 bytes.
    pub fn new(text: &str) -> Option<Self> {
        let mode = Mode::of(text);
        let bits =
            |version| TERMINATOR_BITS + mode.length_bits(version) + mode.data_bits(text.len());
        let has_room = |version, level| bits(version) <= Layout::of(version, level).data() * 8;
        let version = (1..=LAST).find(|version| has_room(*version, Level::Medium))?;
        let stronger = [Level::High, Level::Quartile];
        let level = stronger.into_iter().find(|level| has_room(version, *level));
        Some(written(text, mode, version, level.unwrap_or(Level::Medium)))
    }
}

fn written(text: &str, mode: Mode, version: usize, level: Level) -> QrGrid {
    let layout = Layout::of(version, level);
    let room = layout.data();
    let mut bits = segment(text.as_bytes(), mode, version);
    bits.push(0, (room * 8 - bits.0.len()).min(TERMINATOR_BITS));
    draw(
        version,
        level,
        &interleaved(&bits.into_codewords(room), layout),
    )
}

fn segment(text: &[u8], mode: Mode, version: usize) -> Bits {
    let mut bits = Bits::default();
    bits.push(mode.indicator(), 4);
    bits.push(text.len(), mode.length_bits(version));
    let value = |byte: &u8| {
        ALPHANUMERIC
            .bytes()
            .position(|sign| sign == *byte)
            .unwrap_or(0)
    };
    let number = |bytes: &[u8], base| bytes.iter().fold(0, |sum, byte| sum * base + value(byte));
    match mode {
        Mode::Numeric => {
            for digits in text.chunks(3) {
                bits.push(number(digits, 10), digits.len() * 3 + 1);
            }
        }
        Mode::Alphanumeric => {
            for signs in text.chunks(2) {
                bits.push(number(signs, 45), signs.len() * 5 + 1);
            }
        }
        Mode::Bytes => text
            .iter()
            .for_each(|byte| bits.push(usize::from(*byte), 8)),
    }
    bits
}

fn interleaved(data: &[u8], layout: Layout) -> Vec<u8> {
    let mut rest = data;
    let blocks: Vec<(&[u8], Vec<u8>)> = (0..layout.blocks)
        .map(|block| {
            let (own, others) = rest.split_at(layout.data_in_block(block));
            rest = others;
            (own, parity_of(own, layout.parity))
        })
        .collect();
    let longest = layout.data_in_block(layout.blocks - 1);
    let data = (0..longest).flat_map(|at| blocks.iter().filter_map(move |(data, _)| data.get(at)));
    let parity = (0..layout.parity).flat_map(|at| blocks.iter().map(move |(_, all)| &all[at]));
    data.chain(parity).copied().collect()
}

fn draw(version: usize, level: Level, codewords: &[u8]) -> QrGrid {
    let mut grid = QrGrid::empty(size_of(version));
    draw_patterns(&mut grid, version);
    write_version(&mut grid, version);
    let bits = codewords
        .iter()
        .flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1 == 1));
    let bits = bits.chain(std::iter::repeat(false));
    let data: Vec<([usize; 2], bool)> = data_modules(version).zip(bits).collect();
    let masked = (0..8).map(|mask| {
        let mut grid = grid.clone();
        for (module, bit) in &data {
            grid.set(*module, *bit != is_masked(mask, *module));
        }
        write_format(&mut grid, level, mask);
        grid
    });
    masked.min_by_key(penalty).unwrap_or(grid)
}

fn draw_patterns(grid: &mut QrGrid, version: usize) {
    let size = grid.size();
    for at in 0..size {
        grid.set([at, 6], at % 2 == 0);
        grid.set([6, at], at % 2 == 0);
    }
    for [left, top] in [[0, 0], [size - 7, 0], [0, size - 7]] {
        for y in top.saturating_sub(1)..(top + 8).min(size) {
            for x in left.saturating_sub(1)..(left + 8).min(size) {
                let ring = x.abs_diff(left + 3).max(y.abs_diff(top + 3));
                grid.set([x, y], ring != 2 && ring != 4);
            }
        }
    }
    for [x, y] in alignment_centers(version) {
        for at in 0..25 {
            let module = [x - 2 + at % 5, y - 2 + at / 5];
            let ring = module[0].abs_diff(x).max(module[1].abs_diff(y));
            grid.set(module, ring != 1);
        }
    }
}

fn penalty(grid: &QrGrid) -> usize {
    let size = grid.size();
    let mut sum = 0;
    for is_column in [false, true] {
        for line in 0..size {
            let module = |at: usize| if is_column { [line, at] } else { [at, line] };
            sum += penalty_of_line((0..size).map(|at| grid.is_dark(module(at))));
        }
    }
    for y in 1..size {
        for x in 1..size {
            let square = [[x - 1, y - 1], [x, y - 1], [x - 1, y], [x, y]];
            let dark = square
                .iter()
                .filter(|module| grid.is_dark(**module))
                .count();
            sum += if dark % 4 == 0 { 3 } else { 0 };
        }
    }
    let dark = grid.dark.iter().filter(|is_dark| **is_dark).count();
    sum + (dark * 20).abs_diff(size * size * 10) / (size * size) * 10
}

fn penalty_of_line(modules: impl Iterator<Item = bool>) -> usize {
    let mut runs = vec![(false, QUIET_ZONE)];
    for is_dark in modules.chain([false; QUIET_ZONE]) {
        match runs.last_mut() {
            Some((last, length)) if *last == is_dark => *length += 1,
            _ => runs.push((is_dark, 1)),
        }
    }
    let long = runs.iter().filter(|(_, length)| *length >= 5);
    let long: usize = long.map(|(_, length)| length - 2).sum();
    let like_finders = runs.array_windows().filter(|runs: &&[(bool, usize); 7]| {
        let [before, a, b, c, d, e, after] = runs.map(|(_, length)| length);
        let is_finder = runs[1].0 && [b, c, d, e] == [a, a * 3, a, a];
        is_finder && (before >= a * 4 || after >= a * 4)
    });
    long + like_finders.count() * 40
}

#[cfg(test)]
mod tests {
    use super::super::read::read;
    use super::super::version::LEVELS;
    use super::*;

    #[test]
    fn a_longer_text_makes_a_larger_code_until_there_is_none() {
        let size = |text: &str| QrGrid::new(text).map(|grid| grid.size());
        assert_eq!(size("HELLO WORLD"), Some(21));
        assert_eq!(size("https://tide.example/harbors/7"), Some(29));
        assert_eq!(size(&"7".repeat(5_596)), Some(177));
        assert_eq!(size(&"a".repeat(2_331)), Some(177));
        assert_eq!(size(&"a".repeat(2_332)), None);
    }

    #[test]
    fn each_version_is_read_with_each_level() {
        for version in 1..=LAST {
            for level in LEVELS {
                let grid = written("7:40", Mode::Alphanumeric, version, level);
                assert_eq!(read(&grid).as_deref(), Some("7:40"), "{version} {level:?}");
            }
        }
    }
}

use super::QrGrid;
use super::codewords::repair;
use super::version::{LAST, Layout, data_modules, is_masked, read_format, size_of};
use super::write::{ALPHANUMERIC, Mode};

const TERMINATOR: usize = 0;
const NUMERIC: usize = 1;
const SIGNS: usize = 2;
const PART_OF_SEVERAL: usize = 3;
const BYTES: usize = 4;
const GS1: usize = 5;
const ENCODING: usize = 7;
const GS1_OF_AN_INDUSTRY: usize = 9;

pub(super) fn read(grid: &QrGrid) -> Option<String> {
    read_upright(grid).or_else(|| read_upright(&grid.mirrored()))
}

fn read_upright(grid: &QrGrid) -> Option<String> {
    let version = (1..=LAST).find(|version| size_of(*version) == grid.size())?;
    let (level, mask) = read_format(grid)?;
    let modules = data_modules(version);
    let bits: Vec<bool> = modules
        .map(|module| grid.is_dark(module) != is_masked(mask, module))
        .collect();
    let codewords = bits.as_chunks::<8>().0.iter().map(|bits| {
        let bits = bits.iter();
        bits.fold(0, |value, bit| value << 1 | u8::from(*bit))
    });
    let codewords: Vec<u8> = codewords.collect();
    text_of(&data_in(&codewords, Layout::of(version, level))?, version)
}

fn data_in(codewords: &[u8], layout: Layout) -> Option<Vec<u8>> {
    let sizes = (0..layout.blocks).map(|block| layout.data_in_block(block));
    let mut blocks: Vec<(usize, Vec<u8>)> = sizes.map(|size| (size, Vec::new())).collect();
    let mut codewords = codewords.iter();
    for at in 0..layout.data_in_block(layout.blocks - 1) {
        for (size, block) in &mut blocks {
            if at < *size {
                block.push(*codewords.next()?);
            }
        }
    }
    for _ in 0..layout.parity {
        for (_, block) in &mut blocks {
            block.push(*codewords.next()?);
        }
    }
    let mut data = Vec::new();
    for (size, mut block) in blocks {
        repair(&mut block, layout.parity)?;
        data.extend(&block[..size]);
    }
    Some(data)
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn left(&self) -> usize {
        self.data.len() * 8 - self.at
    }

    fn take(&mut self, count: usize) -> Option<usize> {
        let bits = (self.left() >= count).then(|| self.at..self.at + count)?;
        self.at += count;
        let bit = |at: usize| usize::from(self.data[at / 8] >> (7 - at % 8) & 1);
        Some(bits.fold(0, |value, at| value << 1 | bit(at)))
    }
}

fn text_of(data: &[u8], version: usize) -> Option<String> {
    let mut bits = Bits { data, at: 0 };
    let mut text = Vec::new();
    while bits.left() >= 4 {
        let mode = match bits.take(4)? {
            TERMINATOR => break,
            NUMERIC => Mode::Numeric,
            SIGNS => Mode::Alphanumeric,
            BYTES => Mode::Bytes,
            header => {
                skip_header(&mut bits, header)?;
                continue;
            }
        };
        let length = bits.take(mode.length_bits(version))?;
        read_segment(&mut bits, mode, length, &mut text)?;
    }
    Some(String::from_utf8(text).unwrap_or_else(|text| {
        let latin = text.into_bytes().into_iter();
        latin.map(char::from).collect()
    }))
}

fn skip_header(bits: &mut Bits, header: usize) -> Option<()> {
    let length = match header {
        GS1 => 0,
        GS1_OF_AN_INDUSTRY => 8,
        PART_OF_SEVERAL => 16,
        ENCODING => match bits.take(8)? {
            0..=0x7f => 0,
            0x80..=0xbf => 8,
            _ => 16,
        },
        _ => return None,
    };
    bits.take(length).map(drop)
}

fn read_segment(bits: &mut Bits, mode: Mode, length: usize, text: &mut Vec<u8>) -> Option<()> {
    let (most, bits_of_one, base) = match mode {
        Mode::Numeric => (3, 3, 10),
        Mode::Alphanumeric => (2, 5, 45),
        Mode::Bytes => (1, 7, 256),
    };
    let mut left = length;
    while left > 0 {
        let count = left.min(most);
        let number = bits.take(count * bits_of_one + 1)?;
        if number >= usize::pow(base, count as u32) {
            return None;
        }
        for place in (0..count as u32).rev() {
            let value = number / usize::pow(base, place) % base;
            text.push(match mode {
                Mode::Bytes => value as u8,
                Mode::Numeric | Mode::Alphanumeric => ALPHANUMERIC.as_bytes()[value],
            });
        }
        left -= count;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Chance;

    #[test]
    fn a_text_is_read_as_it_was_written() {
        let long = "00020126580014br.gov.bcb.pix0136".repeat(9);
        let texts = [
            "0123456789012345",
            "TIDE 7:40 / PIER-3",
            "https://tide.example/7",
            "Maré às 7",
            &long,
        ];
        for text in texts {
            let grid = QrGrid::new(text).expect("a code");
            assert_eq!(read(&grid).as_deref(), Some(text));
            assert_eq!(read(&grid.mirrored()).as_deref(), Some(text));
        }
        for length in (1..2_300).step_by(97) {
            let text: String = ('a'..='z').cycle().take(length).collect();
            assert_eq!(read(&QrGrid::new(&text).expect("a code")), Some(text));
        }
    }

    #[test]
    fn a_code_is_read_with_a_part_of_it_covered() {
        let mut chance = Chance::new(11);
        for _ in 0..60 {
            let mut grid = QrGrid::new("https://tide.example/harbors/7").expect("a code");
            let size = grid.size();
            for _ in 0..size * size / 80 {
                let module = [chance.below(size), chance.below(size)];
                grid.set(module, !grid.is_dark(module));
            }
            assert_eq!(
                read(&grid).as_deref(),
                Some("https://tide.example/harbors/7")
            );
        }
    }
}

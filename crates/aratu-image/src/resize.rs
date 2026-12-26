//! Makes images smaller by the mean of what a texel covers, and larger between texels.

use std::ops::Range;

// Selects two of the four channels of a texel, so that both are summed in one operation.
pub(crate) const CHANNEL_PAIR: u32 = 0x00FF_00FF;
// The most texels whose 8-bit channels add up in 16 bits without overflow.
const MAX_BATCH: usize = 256;

type Texel = [u8; 4];

#[derive(Clone, Copy)]
pub(crate) struct Part<'a> {
    texels: &'a [Texel],
    across: usize,
    corner: [usize; 2],
    size: [u32; 2],
}

impl<'a> Part<'a> {
    pub(crate) fn whole(rgba: &'a [u8], size: [u32; 2]) -> Self {
        Self::new(rgba, size[0], [0; 2], size)
    }

    pub(crate) fn new(rgba: &'a [u8], across: u32, corner: [u32; 2], size: [u32; 2]) -> Self {
        Self {
            texels: rgba.as_chunks().0,
            across: across as usize,
            corner: corner.map(|side| side as usize),
            size,
        }
    }

    fn row(&self, row: usize) -> &'a [Texel] {
        let [left, top] = self.corner;
        &self.texels[(top + row) * self.across + left..][..self.size[0] as usize]
    }
}

struct Coverage {
    from: usize,
    first: u32,
    whole: usize,
    last: u32,
    scale: f32,
}

struct CoverageTable {
    spans: Vec<Coverage>,
    one: u32,
}

impl CoverageTable {
    fn new(from: u32, to: u32, window: Range<u32>) -> Self {
        let ratio = f64::from(from) / f64::from(to);
        let one = (1 << 24) / (ratio.ceil() as u32 + 1);
        let share = |part: f64| (part * f64::from(one)).round() as u32;
        let span = |out: u32| {
            let start = f64::from(out) * ratio;
            let end = (start + ratio).min(f64::from(from));
            let (texel, past) = (start.floor(), end.floor());
            let whole = (past - texel - 1.0).max(0.0) as usize;
            let first = share((texel + 1.0).min(end) - start);
            let last = share(if past > texel { end - past } else { 0.0 });
            let total = first + whole as u32 * one + last;
            Coverage {
                from: texel as usize,
                first,
                whole,
                last,
                scale: 1.0 / total as f32,
            }
        };
        Self {
            spans: window.map(span).collect(),
            one,
        }
    }
}

fn widen(pair: u32) -> u64 {
    u64::from(pair & 0xFFFF) | u64::from(pair >> 16) << 32
}

fn shrink_row(source: &[Texel], across: &CoverageTable, row: &mut [[f32; 4]]) {
    for (out, span) in row.iter_mut().zip(&across.spans) {
        let whole = &source[span.from + 1..][..span.whole];
        let (mut even, mut odd) = (0, 0);
        for some in whole.chunks(MAX_BATCH) {
            let (mut evens, mut odds) = (0, 0);
            for texel in some {
                let texel = u32::from_le_bytes(*texel);
                evens += texel & CHANNEL_PAIR;
                odds += texel >> 8 & CHANNEL_PAIR;
            }
            even += widen(evens);
            odd += widen(odds);
        }
        even *= u64::from(across.one);
        odd *= u64::from(across.one);
        let end = (span.from + 1 + span.whole).min(source.len() - 1);
        for (texel, share) in [(span.from, span.first), (end, span.last)] {
            let texel = u32::from_le_bytes(source[texel]);
            even += widen(texel & CHANNEL_PAIR) * u64::from(share);
            odd += widen(texel >> 8 & CHANNEL_PAIR) * u64::from(share);
        }
        let sums = [even, odd, even >> 32, odd >> 32];
        *out = sums.map(|sum| sum as u32 as f32 * span.scale);
    }
}

pub(crate) fn shrink(
    rgba: &[u8],
    width: u32,
    height: u32,
    to_width: u32,
    to_height: u32,
) -> Vec<u8> {
    let whole = Part::whole(rgba, [width, height]);
    shrink_part(whole, [to_width, to_height], [0..to_width, 0..to_height])
}

pub(crate) fn shrink_part(part: Part, to: [u32; 2], window: [Range<u32>; 2]) -> Vec<u8> {
    let [columns, rows] = window;
    let (to_width, to_height) = (columns.len(), rows.len());
    let across = CoverageTable::new(part.size[0], to[0], columns);
    let down = CoverageTable::new(part.size[1], to[1], rows);
    let mut squeezed = (usize::MAX, vec![[0.0; 4]; to_width]);
    let mut sums = vec![[0.0; 4]; to_width];
    let mut shrunk = Vec::with_capacity(to_width * to_height * 4);
    for span in &down.spans {
        sums.fill([0.5; 4]);
        for at in 0..span.whole + 2 {
            let share = match at {
                0 => span.first,
                at if at > span.whole => span.last,
                _ => down.one,
            };
            if share == 0 {
                continue;
            }
            let row = span.from + at;
            if squeezed.0 != row {
                shrink_row(part.row(row), &across, &mut squeezed.1);
                squeezed.0 = row;
            }
            let share = share as f32 * span.scale;
            for (sum, row) in sums.iter_mut().zip(&squeezed.1) {
                for (sum, value) in sum.iter_mut().zip(row) {
                    *sum += value * share;
                }
            }
        }
        shrunk.extend(sums.iter().flatten().map(|sum| *sum as u8));
    }
    shrunk
}

struct Between {
    first: usize,
    second: usize,
    part_of_second: f32,
}

fn texels_around(from: u32, to: u32, window: Range<u32>) -> impl Iterator<Item = Between> {
    let (last, ratio) = (from as usize - 1, f64::from(from) / f64::from(to));
    window.map(move |out| {
        let place = ((f64::from(out) + 0.5) * ratio - 0.5).max(0.0);
        let first = (place as usize).min(last);
        Between {
            first,
            second: (first + 1).min(last),
            part_of_second: (place - first as f64) as f32,
        }
    })
}

pub(crate) fn enlarge_part(part: Part, to: [u32; 2], window: [Range<u32>; 2]) -> Vec<u8> {
    let [columns, rows] = window;
    let count = columns.len() * rows.len();
    let mix = |one: [f32; 4], other: [f32; 4], part: f32| -> [f32; 4] {
        std::array::from_fn(|channel| one[channel] + (other[channel] - one[channel]) * part)
    };
    let across: Vec<Between> = texels_around(part.size[0], to[0], columns).collect();
    let widened = |row: usize| -> Vec<[f32; 4]> {
        let row = part.row(row);
        let at = |at: usize| row[at].map(f32::from);
        let texel = |it: &Between| mix(at(it.first), at(it.second), it.part_of_second);
        across.iter().map(texel).collect()
    };
    let mut kept = [(usize::MAX, Vec::new()), (usize::MAX, Vec::new())];
    let mut enlarged = Vec::with_capacity(count * 4);
    for down in texels_around(part.size[1], to[1], rows) {
        if kept[1].0 == down.first {
            kept.swap(0, 1);
        }
        for (kept, row) in kept.iter_mut().zip([down.first, down.second]) {
            if kept.0 != row {
                *kept = (row, widened(row));
            }
        }
        let [(_, upper), (_, lower)] = &kept;
        for (upper, lower) in upper.iter().zip(lower) {
            let texel = mix(*upper, *lower, down.part_of_second);
            enlarged.extend(texel.map(|channel| (channel + 0.5) as u8));
        }
    }
    enlarged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enlarge(rgba: &[u8], size: [u32; 2], to: [u32; 2]) -> Vec<u8> {
        enlarge_part(Part::whole(rgba, size), to, to.map(|side| 0..side))
    }

    #[test]
    fn a_larger_image_goes_from_one_texel_to_the_next() {
        let row = [[0, 0, 0, 255], [200, 0, 0, 255]].concat();
        let red = |pixels: &[u8]| -> Vec<u8> { pixels.iter().step_by(4).copied().collect() };
        assert_eq!(red(&enlarge(&row, [2, 1], [4, 1])), [0, 50, 150, 200]);
        assert_eq!(red(&enlarge(&row, [1, 2], [1, 4])), [0, 50, 150, 200]);
        assert_eq!(red(&enlarge(&row, [2, 1], [2, 2])), [0, 200, 0, 200]);
        let squares = red(&enlarge(&[row.clone(), row].concat(), [2, 2], [4, 3]));
        assert_eq!(squares, [0, 50, 150, 200].repeat(3));
    }

    #[test]
    fn halving_averages_each_two_by_two_block() {
        let rgba = [
            [0, 0, 0, 255],
            [100, 0, 0, 255],
            [200, 0, 0, 255],
            [255, 255, 255, 255],
        ];
        let flat: Vec<u8> = [rgba[0], rgba[1], rgba[2], rgba[3]].concat();

        let shrunk = shrink(&flat, 2, 2, 1, 1);

        assert_eq!(shrunk, [139, 64, 64, 255]);
    }

    #[test]
    fn a_third_of_a_texel_counts_for_a_third() {
        let row: Vec<u8> = [[0, 0, 0, 255], [0, 0, 0, 255], [255, 0, 0, 255]].concat();

        let shrunk = shrink(&row, 3, 1, 2, 1);

        assert_eq!(
            &shrunk[..4],
            [0, 0, 0, 255],
            "the first texel and half the second"
        );
        assert_eq!(shrunk[4], 170, "half a black texel and a red one");
    }

    #[test]
    fn a_row_that_two_rows_share_counts_in_both() {
        let column: Vec<u8> = [[0, 0, 0, 255], [90, 0, 0, 255], [240, 0, 0, 255]].concat();

        let shrunk = shrink(&column, 1, 3, 1, 2);

        assert_eq!([shrunk[0], shrunk[4]], [30, 190]);
    }

    #[test]
    fn every_source_texel_is_counted_once() {
        for (from, to) in [(7, 3), (100, 33), (1000, 999), (5, 1), (4096, 1), (6, 6)] {
            let CoverageTable { spans, one } = CoverageTable::new(from, to, 0..to);
            let mut counted = vec![0_u64; from as usize + 1];
            for span in &spans {
                counted[span.from] += u64::from(span.first);
                counted[span.from + 1..][..span.whole]
                    .iter_mut()
                    .for_each(|texel| *texel += u64::from(one));
                counted[span.from + 1 + span.whole] += u64::from(span.last);
            }
            assert_eq!(counted[from as usize], 0, "{from} to {to}: past the last");
            for texel in &counted[..from as usize] {
                assert!(texel.abs_diff(u64::from(one)) <= 2, "{from} to {to}");
            }
        }
    }

    #[test]
    fn an_even_color_stays_as_it_is_at_any_size() {
        for (from, to) in [(300, 299), (300, 7), (3000, 1), (4096, 3)] {
            let color = [255, 1, 128, 254];
            let row = color.repeat(from as usize);
            assert_eq!(shrink(&row, from, 1, to, 1), color.repeat(to as usize));
            assert_eq!(shrink(&row, 1, from, 1, to), color.repeat(to as usize));
        }
    }

    #[test]
    fn a_smaller_image_is_the_mean_of_what_it_covers_to_a_level() {
        let (width, height, to_width, to_height) = (61, 47, 17, 11);
        let texel = |at: usize| (at * 7919 % 256) as u8;
        let source: Vec<u8> = (0..width * height * 4).map(texel).collect();
        let shrunk = shrink(
            &source,
            width as u32,
            height as u32,
            to_width as u32,
            to_height as u32,
        );
        let covered = |out: usize, of: usize, from: usize, to: usize| {
            let ratio = from as f64 / to as f64;
            let (start, end) = (out as f64 * ratio, (out + 1) as f64 * ratio);
            (end.min(of as f64 + 1.0) - start.max(of as f64)).max(0.0) / ratio
        };
        for (at, value) in shrunk.iter().enumerate() {
            let (x, y, channel) = (at / 4 % to_width, at / 4 / to_width, at % 4);
            let mut mean = 0.0;
            for row in 0..height {
                for column in 0..width {
                    let share =
                        covered(x, column, width, to_width) * covered(y, row, height, to_height);
                    mean += share * f64::from(source[(row * width + column) * 4 + channel]);
                }
            }
            assert!(
                (mean - f64::from(*value)).abs() < 0.51,
                "{at}: {mean} and {value}"
            );
        }
    }
}

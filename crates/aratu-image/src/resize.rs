//! Makes images smaller by the mean of what a texel covers, and larger between texels. A smaller one
//! is made of rows that come one after another, so that the large one need never be in memory.

use std::ops::Range;

pub(crate) type Texel = [u8; 4];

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

const SHARE_BITS: u32 = 15;
const ALL_SHARES: u64 = 1 << SHARE_BITS;
const BITS_BELOW_A_LEVEL: u32 = 8;

struct Shares {
    firsts: Vec<usize>,
    at_once: usize,
    all: Vec<u16>,
}

impl Shares {
    // A texel of the large image has `to` parts, and one of the small image `from` of them.
    fn new(from: u32, to: u32, window: Range<u32>) -> Self {
        let (from, to) = (u64::from(from), u64::from(to));
        let covered = |out: u32| {
            let start = u64::from(out) * from;
            (start / to, (start + from).div_ceil(to))
        };
        let counts = window.clone().map(covered).map(|(first, end)| end - first);
        let at_once = counts.max().unwrap_or(1) as usize;
        let mut all = Vec::with_capacity(window.len() * at_once);
        let mut firsts = Vec::with_capacity(window.len());
        for out in window {
            let (start, (first, _)) = (u64::from(out) * from, covered(out));
            let until = |texel: u64| {
                let parts = ((texel + 1) * to).min(start + from) - start;
                (parts * ALL_SHARES + from / 2) / from
            };
            let mut before = 0;
            for texel in first..first + at_once as u64 {
                let share = until(texel) - before;
                before += share;
                all.push(share as u16);
            }
            firsts.push(first as usize);
        }
        Self {
            firsts,
            at_once,
            all,
        }
    }

    fn of(&self, out: usize) -> Option<(usize, &[u16])> {
        let first = *self.firsts.get(out)?;
        Some((first, &self.all[out * self.at_once..][..self.at_once]))
    }
}

pub(crate) struct Shrinker {
    across: Shares,
    down: Shares,
    columns: Range<usize>,
    sums: Vec<[u32; 4]>,
    means: Vec<[u16; 4]>,
    row: usize,
    made: usize,
    shrunk: Vec<Texel>,
}

impl Shrinker {
    pub(crate) fn new(from: [u32; 2], to: [u32; 2], window: [Range<u32>; 2]) -> Self {
        let count = window[0].len() * window[1].len();
        let [columns, rows] = window;
        let mut across = Shares::new(from[0], to[0], columns);
        let left = across.firsts.first().copied().unwrap_or_default();
        let last = across.firsts.last().copied().unwrap_or_default();
        across.firsts.iter_mut().for_each(|first| *first -= left);
        let columns = left..(last + across.at_once).min(from[0] as usize);
        let with_some_past_the_side = columns.len() + across.at_once;
        Self {
            down: Shares::new(from[1], to[1], rows),
            sums: vec![[0; 4]; columns.len()],
            means: vec![[0; 4]; with_some_past_the_side],
            across,
            columns,
            row: 0,
            made: 0,
            shrunk: Vec::with_capacity(count),
        }
    }

    pub(crate) fn push(&mut self, row: &[Texel]) {
        let row = &row[self.columns.clone()];
        while let Some((first, shares)) = self.down.of(self.made) {
            let Some(at) = self.row.checked_sub(first) else {
                break;
            };
            add_row(&mut self.sums, row, shares[at]);
            if shares.get(at + 1).is_some_and(|next| *next > 0) {
                break;
            }
            self.finish_row();
        }
        self.row += 1;
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.shrunk.into_flattened()
    }

    fn finish_row(&mut self) {
        let sums = self.sums.as_flattened_mut().iter_mut();
        for (mean, sum) in self.means.as_flattened_mut().iter_mut().zip(sums) {
            *mean = rounded(std::mem::take(sum), SHARE_BITS - BITS_BELOW_A_LEVEL) as u16;
        }
        let (means, across, into) = (&self.means, &self.across, &mut self.shrunk);
        match across.at_once {
            2 => squeeze_unrolled::<2>(means, across, into),
            3 => squeeze_unrolled::<3>(means, across, into),
            4 => squeeze_unrolled::<4>(means, across, into),
            _ => squeeze(means, across, into),
        }
        self.made += 1;
    }
}

fn rounded(sum: u32, bits: u32) -> u32 {
    (sum + (1 << (bits - 1))) >> bits
}

fn add_row(sums: &mut [[u32; 4]], row: &[Texel], share: u16) {
    let sums = sums.as_flattened_mut().iter_mut();
    for (sum, channel) in sums.zip(row.as_flattened()) {
        *sum += u32::from(*channel) * u32::from(share);
    }
}

fn squeeze_unrolled<const AT_ONCE: usize>(
    means: &[[u16; 4]],
    across: &Shares,
    into: &mut Vec<Texel>,
) {
    let shares = across.all.as_chunks::<AT_ONCE>().0;
    into.extend(across.firsts.iter().zip(shares).map(|(first, shares)| {
        let covered = means[*first..].first_chunk::<AT_ONCE>();
        mean_of(covered.expect("texels past the side"), shares)
    }));
}

fn squeeze(means: &[[u16; 4]], across: &Shares, into: &mut Vec<Texel>) {
    let shares = across.all.chunks_exact(across.at_once);
    into.extend(across.firsts.iter().zip(shares).map(|(first, shares)| {
        let covered = &means[*first..][..shares.len()];
        mean_of(covered, shares)
    }));
}

#[inline]
fn mean_of(texels: &[[u16; 4]], shares: &[u16]) -> Texel {
    let mut sum = [0; 4];
    for (texel, share) in texels.iter().zip(shares) {
        for (sum, channel) in sum.iter_mut().zip(texel) {
            *sum += u32::from(*channel) * u32::from(*share);
        }
    }
    sum.map(|sum| rounded(sum, SHARE_BITS + BITS_BELOW_A_LEVEL) as u8)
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
    let mut shrinker = Shrinker::new(part.size, to, window);
    for row in 0..part.size[1] as usize {
        shrinker.push(part.row(row));
    }
    shrinker.finish()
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
    fn every_source_texel_counts_the_same_and_each_mean_has_all_its_shares() {
        for (from, to) in [(7, 3), (100, 33), (1000, 999), (5, 1), (4096, 1), (6, 6)] {
            let shares = Shares::new(from, to, 0..to);
            let mut counted = vec![0_u64; from as usize + shares.at_once];
            for out in 0..to as usize {
                let (first, shares) = shares.of(out).expect("a texel");
                let all: u64 = shares.iter().map(|share| u64::from(*share)).sum();
                assert_eq!(all, ALL_SHARES, "{out} of {from} to {to}");
                for (counted, share) in counted[first..].iter_mut().zip(shares) {
                    *counted += u64::from(*share);
                }
            }
            let (within, past) = counted.split_at(from as usize);
            let even = ALL_SHARES * u64::from(to) / u64::from(from);
            assert!(past.iter().all(|counted| *counted == 0), "{from} to {to}");
            for counted in within {
                assert!(counted.abs_diff(even) <= 2, "{counted}, {from} to {to}");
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

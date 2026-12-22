//! Area averaging: each texel of the smaller image is the mean of the source area it covers.

/// Red and blue, or green and alpha once shifted, of a texel read as one number.
const PAIR: u32 = 0x00FF_00FF;
/// The most texels of which a pair of channels adds up in 16 bits each.
const MANY: usize = 256;

/// The source texels one output texel covers: some whole, and a share of the one at each end.
struct Span {
    from: usize,
    first: u32,
    whole: usize,
    last: u32,
    /// What makes the sum of all that is covered a mean.
    scale: f32,
}

/// How the source texels of a side go to fewer, and the share that a whole one has.
struct Spans {
    spans: Vec<Span>,
    one: u32,
}

impl Spans {
    fn new(from: u32, to: u32) -> Self {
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
            Span {
                from: texel as usize,
                first,
                whole,
                last,
                scale: 1.0 / total as f32,
            }
        };
        Self {
            spans: (0..to).map(span).collect(),
            one,
        }
    }
}

/// A pair of sums of 16 bits as one of 32.
fn apart(pair: u32) -> u64 {
    u64::from(pair & 0xFFFF) | u64::from(pair >> 16) << 32
}

/// Makes each texel of a smaller row the mean of what it covers of a source row.
fn squeeze(source: &[[u8; 4]], across: &Spans, row: &mut [[f32; 4]]) {
    for (out, span) in row.iter_mut().zip(&across.spans) {
        let whole = &source[span.from + 1..][..span.whole];
        let (mut even, mut odd) = (0, 0);
        for some in whole.chunks(MANY) {
            let (mut evens, mut odds) = (0, 0);
            for texel in some {
                let texel = u32::from_le_bytes(*texel);
                evens += texel & PAIR;
                odds += texel >> 8 & PAIR;
            }
            even += apart(evens);
            odd += apart(odds);
        }
        even *= u64::from(across.one);
        odd *= u64::from(across.one);
        let end = (span.from + 1 + span.whole).min(source.len() - 1);
        for (texel, share) in [(span.from, span.first), (end, span.last)] {
            let texel = u32::from_le_bytes(source[texel]);
            even += apart(texel & PAIR) * u64::from(share);
            odd += apart(texel >> 8 & PAIR) * u64::from(share);
        }
        let sums = [even, odd, even >> 32, odd >> 32];
        *out = sums.map(|sum| sum as u32 as f32 * span.scale);
    }
}

/// Shrinks premultiplied RGBA from `width` x `height` to `to_width` x `to_height`, a row at a time.
pub(crate) fn shrink(
    rgba: &[u8],
    width: u32,
    height: u32,
    to_width: u32,
    to_height: u32,
) -> Vec<u8> {
    let (across, down) = (Spans::new(width, to_width), Spans::new(height, to_height));
    let (texels, _) = rgba.as_chunks::<4>();
    let (width, to_width) = (width as usize, to_width as usize);
    let mut squeezed = (usize::MAX, vec![[0.0; 4]; to_width]);
    let mut sums = vec![[0.0; 4]; to_width];
    let mut shrunk = Vec::with_capacity(to_width * to_height as usize * 4);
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
                squeeze(&texels[row * width..][..width], &across, &mut squeezed.1);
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

#[cfg(test)]
mod tests {
    use super::*;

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
            let Spans { spans, one } = Spans::new(from, to);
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

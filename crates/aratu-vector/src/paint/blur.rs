//! Blurs and grows pixels. Both go down the rows, a whole row at a time, which a processor does many
//! values at once, and then across them in the same way, turned. Outside there is nothing.

use crate::Point;

// Three averages in a row are close to a normal distribution, from this deviation on.
const LEAST_AVERAGED: f32 = 2.0;
const WIDEST: f32 = 4_000.0;
const REACH_IN_DEVIATIONS: f32 = 3.0;
const TILE: usize = 16;

enum Way {
    Nothing,
    Averages([[usize; 2]; 3]),
    Weights(Vec<f32>),
}

pub(super) fn blur(values: &[u8], [width, channels]: [usize; 2], [across, down]: Point) -> Vec<u8> {
    let height = values.len() / channels / width;
    let blurred = Way::of(down).go_down(values, width * channels);
    let turned = transposed(&blurred, [width, channels]);
    let blurred = Way::of(across).go_down(&turned, height * channels);
    transposed(&blurred, [height, channels])
}

pub(super) fn grow(
    values: &[u8],
    [width, channels]: [usize; 2],
    [across, down]: [i32; 2],
) -> Vec<u8> {
    let height = values.len() / channels / width;
    let grown = grown_down(values, width * channels, down);
    let turned = transposed(&grown, [width, channels]);
    let grown = grown_down(&turned, height * channels, across);
    transposed(&grown, [height, channels])
}

impl Way {
    fn of(deviation: f32) -> Self {
        let deviation = deviation.min(WIDEST);
        if deviation < LEAST_AVERAGED {
            let weights = weights(deviation);
            return if weights.len() > 1 {
                Self::Weights(weights)
            } else {
                Self::Nothing
            };
        }
        let size = deviation * 3.0 * std::f32::consts::TAU.sqrt() / 4.0 + 0.5;
        let (size, half) = (size as usize, size as usize / 2);
        Self::Averages(if size % 2 == 1 {
            [[half, half]; 3]
        } else {
            [[half, half - 1], [half - 1, half], [half, half]]
        })
    }

    fn go_down(&self, values: &[u8], across: usize) -> Vec<u8> {
        match self {
            Self::Nothing => values.to_vec(),
            Self::Averages(windows) => {
                let mut with_eight_more_bits: Vec<u16> =
                    values.iter().map(|value| u16::from(*value) << 8).collect();
                let mut spare = vec![0; values.len()];
                for window in windows {
                    average(&with_eight_more_bits, &mut spare, across, *window);
                    std::mem::swap(&mut with_eight_more_bits, &mut spare);
                }
                let byte = |value: &u16| (value.saturating_add(128) >> 8) as u8;
                with_eight_more_bits.iter().map(byte).collect()
            }
            Self::Weights(weights) => weighed(values, across, weights),
        }
    }
}

fn average(from: &[u16], to: &mut [u16], across: usize, [before, after]: [usize; 2]) {
    let share = 1.0 / (before + after + 1) as f32;
    let row = |at: usize| from.chunks_exact(across).nth(at);
    let mut sums = vec![0_u32; across];
    for enters in from.chunks_exact(across).take(after) {
        add(&mut sums, enters);
    }
    for (at, to) in to.chunks_exact_mut(across).enumerate() {
        if let Some(enters) = row(at + after) {
            add(&mut sums, enters);
        }
        for (to, sum) in to.iter_mut().zip(&sums) {
            *to = (*sum as f32 * share + 0.5) as u16;
        }
        if let Some(leaves) = at.checked_sub(before).and_then(row) {
            for (sum, value) in sums.iter_mut().zip(leaves) {
                *sum -= u32::from(*value);
            }
        }
    }
}

fn add(sums: &mut [u32], values: &[u16]) {
    for (sum, value) in sums.iter_mut().zip(values) {
        *sum += u32::from(*value);
    }
}

fn weighed(values: &[u8], across: usize, weights: &[f32]) -> Vec<u8> {
    let reach = weights.len() / 2;
    let mut sums = vec![0.0; across];
    let mut weighed = Vec::with_capacity(values.len());
    for at in 0..values.len() / across {
        let first = at.saturating_sub(reach);
        sums.fill(0.5);
        let near = values[first * across..].chunks_exact(across);
        for (row, weight) in near.zip(&weights[first + reach - at..]) {
            for (sum, value) in sums.iter_mut().zip(row) {
                *sum += f32::from(*value) * weight;
            }
        }
        weighed.extend(sums.iter().map(|sum| *sum as u8));
    }
    weighed
}

fn weights(deviation: f32) -> Vec<f32> {
    if deviation <= 0.0 {
        return Vec::new();
    }
    let reach = (REACH_IN_DEVIATIONS * deviation).ceil() as i32;
    let falloff = |at: i32| (-0.5 * (at as f32 / deviation).powi(2)).exp();
    let weights: Vec<f32> = (-reach..=reach).map(falloff).collect();
    let all: f32 = weights.iter().sum();
    weights.into_iter().map(|weight| weight / all).collect()
}

fn grown_down(values: &[u8], across: usize, by: i32) -> Vec<u8> {
    let reach = by.unsigned_abs() as usize;
    match by {
        0 => values.to_vec(),
        1.. => picked_down(values, across, reach, u8::max),
        _ => picked_down(values, across, reach, u8::min),
    }
}

// In blocks as long as the window, the most from each row to the end of its block, and from the start
// of the next one to where the window ends, are the most of the window.
fn picked_down(
    values: &[u8],
    across: usize,
    reach: usize,
    pick: impl Fn(u8, u8) -> u8 + Copy,
) -> Vec<u8> {
    let take = |to: &mut [u8], from: &[u8]| {
        for (to, from) in to.iter_mut().zip(from) {
            *to = pick(*to, *from);
        }
    };
    let window = 2 * reach + 1;
    let rows = (values.len() / across + 2 * reach).next_multiple_of(window);
    let mut to_end = vec![0; rows * across];
    to_end[reach * across..][..values.len()].copy_from_slice(values);
    let mut from_start = to_end.clone();
    for block in to_end.chunks_exact_mut(window * across) {
        for at in (1..window).rev() {
            let (above, below) = block.split_at_mut(at * across);
            take(&mut above[(at - 1) * across..], &below[..across]);
        }
    }
    for block in from_start.chunks_exact_mut(window * across) {
        for at in 1..window {
            let (above, below) = block.split_at_mut(at * across);
            take(&mut below[..across], &above[(at - 1) * across..]);
        }
    }
    to_end.truncate(values.len());
    take(&mut to_end, &from_start[(window - 1) * across..]);
    to_end
}

fn transposed(values: &[u8], [width, channels]: [usize; 2]) -> Vec<u8> {
    match channels {
        1 => transposed_by::<1>(values, width),
        _ => transposed_by::<4>(values, width),
    }
}

fn transposed_by<const N: usize>(values: &[u8], width: usize) -> Vec<u8> {
    let height = values.len() / N / width;
    let (pixels, _) = values.as_chunks::<N>();
    let mut turned = values.to_vec();
    let (to, _) = turned.as_chunks_mut::<N>();
    for top in (0..height).step_by(TILE) {
        for left in (0..width).step_by(TILE) {
            for y in top..(top + TILE).min(height) {
                for x in left..(left + TILE).min(width) {
                    to[x * height + y] = pixels[y * width + x];
                }
            }
        }
    }
    turned
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 101;

    fn dot(side: usize) -> Vec<u8> {
        let mut pixels = vec![0; side * side];
        pixels[side / 2 * side + side / 2] = 255;
        pixels
    }

    #[test]
    fn a_line_is_spread_by_the_deviation_across_it() {
        let mut line = vec![0_u8; SIDE * SIDE];
        line[SIDE / 2 * SIDE..][..SIDE].fill(255);
        for deviation in [0.7, 1.6, 2.0, 3.0, 5.5, 12.0] {
            let blurred = blur(&line, [SIDE, 1], [0.0, deviation]);
            let column = blurred.iter().skip(50).step_by(SIDE);
            let column: Vec<f32> = column.map(|value| f32::from(*value)).collect();
            let all: f32 = column.iter().sum();
            assert!((all - 255.0).abs() < 8.0, "{deviation}: {all} of its light");
            let away = (0..SIDE).map(|y| (y as f32 - 50.0).powi(2));
            let squares: f32 = away.zip(&column).map(|(away, value)| away * value).sum();
            let spread = (squares / all).sqrt();
            assert!(
                (spread - deviation).abs() < 0.12 * deviation,
                "{spread} for {deviation}"
            );
        }
        assert_eq!(blur(&line, [SIDE, 1], [0.0; 2]), line);
    }

    #[test]
    fn both_axes_are_blurred_alike() {
        let blurred = blur(&dot(SIDE), [SIDE, 1], [3.0, 1.2]);
        let turned = blur(&dot(SIDE), [SIDE, 1], [1.2, 3.0]);
        let turned = transposed(&turned, [SIDE, 1]);
        let most = blurred.iter().zip(&turned);
        let most = most.map(|(one, other)| one.abs_diff(*other)).max();
        assert!(most <= Some(1), "{most:?}");
    }

    #[test]
    fn a_plain_middle_stays_as_it_is_and_the_edge_is_halved() {
        let inside = 20..60;
        let color = [40, 80, 120, 200];
        let pixels = (0..80 * 80).flat_map(|at| {
            let is_inside = inside.contains(&(at % 80)) && inside.contains(&(at / 80));
            if is_inside { color } else { [0; 4] }
        });
        let blurred = blur(&pixels.collect::<Vec<_>>(), [80, 4], [4.0; 2]);
        assert_eq!(blurred[(40 * 80 + 40) * 4..][..4], color);
        let edge = [19, 20].map(|x| f32::from(blurred[(40 * 80 + x) * 4 + 3]));
        assert!((edge[0] + edge[1] - 200.0).abs() <= 2.0, "{edge:?}");
    }

    #[test]
    fn a_dot_grows_to_a_box_and_shrinks_away() {
        let lit = |pixels: &[u8]| {
            pixels
                .iter()
                .map(|value| usize::from(value / 255))
                .sum::<usize>()
        };
        let grown = grow(&dot(11), [11, 1], [2, 1]);
        assert_eq!((lit(&grown), grown[4 * 11 + 3]), (5 * 3, 255));
        assert_eq!(grow(&grown, [11, 1], [-2, -1]), dot(11));
        assert_eq!(lit(&grow(&dot(11), [11, 1], [-1, 0])), 0);
        let all = vec![255_u8; 11 * 11];
        assert_eq!(
            lit(&grow(&all, [11, 1], [-1, -1])),
            9 * 9,
            "nothing is outside"
        );
    }
}

//! Area averaging: each texel of the smaller image is the mean of the source area it covers.

/// The source texels one output texel covers, with the share each one has in it.
fn taps(from: u32, to: u32) -> Vec<Vec<(usize, f32)>> {
    let ratio = f64::from(from) / f64::from(to);
    (0..to)
        .map(|out| {
            let start = f64::from(out) * ratio;
            let end = start + ratio;
            let mut taps = Vec::with_capacity(ratio.ceil() as usize + 1);
            let mut texel = start.floor() as u32;
            while f64::from(texel) < end && texel < from {
                let low = f64::from(texel).max(start);
                let high = f64::from(texel + 1).min(end);
                if high > low {
                    taps.push((texel as usize, ((high - low) / ratio) as f32));
                }
                texel += 1;
            }
            taps
        })
        .collect()
}

/// Shrinks premultiplied RGBA from `width` x `height` to `to_width` x `to_height`.
pub(crate) fn shrink(
    rgba: &[u8],
    width: u32,
    height: u32,
    to_width: u32,
    to_height: u32,
) -> Vec<u8> {
    let across = taps(width, to_width);
    let down = taps(height, to_height);
    let row_texels = to_width as usize * 4;
    let mut rows = vec![0.0_f32; height as usize * row_texels];
    for (source, row) in rgba
        .chunks_exact(width as usize * 4)
        .zip(rows.chunks_exact_mut(row_texels))
    {
        for (out, taps) in row.chunks_exact_mut(4).zip(&across) {
            for &(texel, share) in taps {
                for channel in 0..4 {
                    out[channel] += f32::from(source[texel * 4 + channel]) * share;
                }
            }
        }
    }
    let mut shrunk = vec![0_u8; to_height as usize * row_texels];
    for (out_row, taps) in shrunk.chunks_exact_mut(row_texels).zip(&down) {
        let mut sums = vec![0.0_f32; row_texels];
        for &(texel, share) in taps {
            let row = &rows[texel * row_texels..(texel + 1) * row_texels];
            for (sum, value) in sums.iter_mut().zip(row) {
                *sum += value * share;
            }
        }
        for (out, sum) in out_row.iter_mut().zip(&sums) {
            *out = (sum + 0.5).clamp(0.0, 255.0) as u8;
        }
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
    fn every_source_texel_is_counted_once() {
        for (from, to) in [(7, 3), (100, 33), (1000, 999), (5, 1)] {
            let total: f32 = taps(from, to)
                .iter()
                .flatten()
                .map(|(_, share)| share)
                .sum();
            assert!((total - to as f32).abs() < 1e-3, "{from} to {to}: {total}");
        }
    }
}

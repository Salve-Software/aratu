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

/// Adds up what each texel of a smaller row covers of a source row.
fn squeeze(source: &[[u8; 4]], across: &[Vec<(usize, f32)>], row: &mut [[f32; 4]]) {
    for (out, taps) in row.iter_mut().zip(across) {
        *out = [0.0; 4];
        for &(texel, share) in taps {
            for (sum, value) in out.iter_mut().zip(source[texel]) {
                *sum += f32::from(value) * share;
            }
        }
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
    let (across, down) = (taps(width, to_width), taps(height, to_height));
    let (texels, _) = rgba.as_chunks::<4>();
    let (width, to_width) = (width as usize, to_width as usize);
    let mut squeezed = (usize::MAX, vec![[0.0; 4]; to_width]);
    let mut sums = vec![[0.0; 4]; to_width];
    let mut shrunk = Vec::with_capacity(to_width * to_height as usize * 4);
    for taps in &down {
        sums.fill([0.0; 4]);
        for &(at, share) in taps {
            if squeezed.0 != at {
                squeeze(&texels[at * width..][..width], &across, &mut squeezed.1);
                squeezed.0 = at;
            }
            for (sum, row) in sums.iter_mut().zip(&squeezed.1) {
                for (sum, value) in sum.iter_mut().zip(row) {
                    *sum += value * share;
                }
            }
        }
        shrunk.extend(sums.iter().flatten().map(|sum| (sum + 0.5) as u8));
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

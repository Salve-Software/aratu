//! Shadows of the shape of an image: what it covers, blurred. The more it is blurred, the fewer
//! texels say as much.

use aratu_scene::Image;

use crate::{Coverage, Frame};

const REACH_IN_DEVIATIONS: f32 = 3.0;
const TEXELS_PER_DEVIATION: f32 = 2.0;
const MOST_TEXELS: u32 = 2_048;
// Averaging pixels into texels and drawing these smoothly blur too, by about this in all.
const ADDED_VARIANCE: f32 = 0.25;
const POINTS_IN_A_TEXEL: usize = 8;

const STEPS_IN_A_PIXEL: f32 = 8.0;

/// The shadows to make of an image: how it is in its box, and the deviations of their blurs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shading {
    frame: Frame,
    deviations: Vec<u32>,
}

impl Shading {
    /// Takes the deviations in pixels.
    pub fn new(frame: Frame, deviations: impl IntoIterator<Item = f32>) -> Self {
        let steps = |deviation: f32| (deviation * STEPS_IN_A_PIXEL).round() as u32;
        Self {
            frame,
            deviations: deviations.into_iter().map(steps).collect(),
        }
    }

    /// Returns a shadow of what is covered for each deviation.
    pub fn of(&self, coverage: &Coverage) -> Vec<Shade> {
        let deviations = self.deviations.iter();
        let shades = deviations.map(|steps| coverage.shade(*steps as f32 / STEPS_IN_A_PIXEL));
        shades.collect()
    }

    /// Returns the shadows of an image. One for `Fit::Center` that was cut takes `points`.
    pub fn of_image(&self, image: &Image, points: Option<[f32; 2]>) -> Vec<Shade> {
        self.of(&Coverage::of_points(image, points, &self.frame))
    }

    /// Returns the shadows of an image that was made for its box, a texel for each pixel.
    pub fn of_pixels(&self, image: &Image) -> Vec<Shade> {
        self.of(&Coverage::of_all(image))
    }
}

/// How much a shadow shades each of its texels, in rows from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Shade {
    pub size: [u32; 2],
    pub texels: Vec<u8>,
    /// Its corners, in parts of what casts it: `[0.0, 0.0]` is the top left one of that.
    pub ends: [[f32; 2]; 2],
}

impl Coverage {
    fn shade(&self, deviation: f32) -> Shade {
        let step = self.pixels_in_a_texel(deviation);
        let (size, texels) = self.averaged(step);
        let own = deviation / step as f32;
        let own = if step > 1 {
            (own * own - ADDED_VARIANCE).max(0.0).sqrt()
        } else {
            own
        };
        let weights = weights(own);
        let reach = weights.len() as u32 / 2;
        let across = blurred_rows(&texels, size[0] as usize, &weights);
        let wide = size[0] + 2 * reach;
        let texels = blurred_columns(&across, wide as usize, &weights);
        let from = -((reach * step) as f32);
        let end = |side: usize| ((size[side] + reach) * step) as f32;
        let part = |side: usize, at: f32| at / self.size[side] as f32;
        Shade {
            size: [wide, size[1] + 2 * reach],
            texels,
            ends: [
                [part(0, from), part(1, from)],
                [part(0, end(0)), part(1, end(1))],
            ],
        }
    }

    fn pixels_in_a_texel(&self, deviation: f32) -> u32 {
        let smooth = (deviation / TEXELS_PER_DEVIATION) as u32;
        let longest = self.size[0].max(self.size[1]);
        smooth.max(longest.div_ceil(MOST_TEXELS)).max(1)
    }

    fn averaged(&self, step: u32) -> ([u32; 2], Vec<f32>) {
        let size = self.size.map(|side| side.div_ceil(step));
        let (columns, step) = (size[0] as usize, step as usize);
        let share = 1.0 / (step * step) as f32;
        let mut texels = Vec::with_capacity(columns * size[1] as usize);
        let mut sums = vec![0_u32; columns];
        for rows in self.texels.chunks(self.size[0] as usize * step) {
            sums.fill(0);
            for row in rows.chunks_exact(self.size[0] as usize) {
                for (sum, some) in sums.iter_mut().zip(row.chunks(step)) {
                    *sum += some.iter().map(|texel| u32::from(*texel)).sum::<u32>();
                }
            }
            texels.extend(sums.iter().map(|sum| *sum as f32 * share));
        }
        (size, texels)
    }
}

// The parts of a normal distribution that fall in each texel around one, which make the edge of a box
// exact where it is between two of them.
fn weights(deviation: f32) -> Vec<f32> {
    if deviation <= 0.0 {
        return vec![1.0];
    }
    let reach = (REACH_IN_DEVIATIONS * deviation).ceil() as i32;
    let weight = |away: i32| {
        let points =
            (0..POINTS_IN_A_TEXEL).map(|point| (point as f32 + 0.5) / POINTS_IN_A_TEXEL as f32);
        let away = points.map(|point| (away as f32 - 0.5 + point) / deviation);
        away.map(|away| (-0.5 * away * away).exp()).sum()
    };
    let weights: Vec<f32> = (-reach..=reach).map(weight).collect();
    let sum: f32 = weights.iter().sum();
    weights.into_iter().map(|weight| weight / sum).collect()
}

fn blurred_rows(texels: &[f32], width: usize, weights: &[f32]) -> Vec<f32> {
    let wide = width + weights.len() - 1;
    let mut rows = vec![0.0; texels.len() / width * wide];
    for (row, texels) in rows.chunks_exact_mut(wide).zip(texels.chunks_exact(width)) {
        for (at, weight) in weights.iter().enumerate() {
            for (sum, texel) in row[at..].iter_mut().zip(texels) {
                *sum += texel * weight;
            }
        }
    }
    rows
}

fn blurred_columns(rows: &[f32], width: usize, weights: &[f32]) -> Vec<u8> {
    let height = rows.len() / width;
    let mut texels = Vec::with_capacity((height + weights.len() - 1) * width);
    let mut sums = vec![0.0; width];
    for down in 0..height + weights.len() - 1 {
        sums.fill(0.5);
        let first = (down + 1).saturating_sub(weights.len());
        for at in first..=down.min(height - 1) {
            let weight = weights[down - at];
            for (sum, texel) in sums.iter_mut().zip(&rows[at * width..][..width]) {
                *sum += texel * weight;
            }
        }
        texels.extend(sums.iter().map(|sum| *sum as u8));
    }
    texels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_covered(size: [u32; 2]) -> Coverage {
        Coverage {
            size,
            texels: vec![255; (size[0] * size[1]) as usize],
            image_size: size.map(|side| side as f32),
        }
    }

    fn drawn_smoothly(shade: &Shade, of: [u32; 2], at: [f32; 2]) -> f32 {
        let [start, end] = shade.ends;
        let place = |side: usize| {
            let [start, end] = [start[side], end[side]].map(|end| end * of[side] as f32);
            (at[side] - start) / (end - start) * shade.size[side] as f32 - 0.5
        };
        let [x, y] = [place(0), place(1)];
        let texel = |across: f32, down: f32| {
            let [width, height] = shade.size.map(|side| side as f32);
            let is_inside = (0.0..width).contains(&across) && (0.0..height).contains(&down);
            let at = (down * width + across) as usize;
            f32::from(if is_inside { shade.texels[at] } else { 0 })
        };
        let row = |down: f32| {
            let (left, right) = (texel(x.floor(), down), texel(x.floor() + 1.0, down));
            left + (right - left) * (x - x.floor())
        };
        let (above, below) = (row(y.floor()), row(y.floor() + 1.0));
        above + (below - above) * (y - y.floor())
    }

    fn normal_distribution_up(to: f32) -> f32 {
        let steps = 2_000;
        let step = (to + 6.0).max(0.0) / steps as f32;
        let density = |at: f32| (-0.5 * at * at).exp() / std::f32::consts::TAU.sqrt();
        (0..steps)
            .map(|at| density(-6.0 + (at as f32 + 0.5) * step) * step)
            .sum()
    }

    #[test]
    fn the_shade_of_a_box_is_its_blur_at_any_deviation() {
        let size = [120, 75];
        for deviation in [0.7, 2.0, 3.5, 4.0, 7.9, 12.0, 31.0] {
            let shade = all_covered(size).shade(deviation);
            let part = |side: usize, at: f32| {
                let end = size[side] as f32;
                normal_distribution_up(at / deviation)
                    - normal_distribution_up((at - end) / deviation)
            };
            for (x, y) in [
                (60.5, 37.5),
                (0.5, 37.5),
                (3.5, 71.5),
                (-4.5, 20.5),
                (118.5, 80.5),
            ] {
                let expected = 255.0 * part(0, x) * part(1, y);
                let shown = drawn_smoothly(&shade, size, [x, y]);
                assert!(
                    (shown - expected).abs() < 4.0,
                    "{shown} for {expected} at {x}, {y}, with {deviation}"
                );
            }
        }
    }

    #[test]
    fn a_shade_ends_three_deviations_away_from_what_casts_it() {
        let size = [121, 75];
        for deviation in [0.7, 2.0, 5.0, 8.0, 13.0, 31.0] {
            let shade = all_covered(size).shade(deviation);
            let place = |side: usize, at: u32| {
                let [start, end] = [shade.ends[0][side], shade.ends[1][side]];
                (start + (end - start) * at as f32 / shade.size[side] as f32) * size[side] as f32
            };
            let farthest = |side: usize, at: u32| {
                let past_the_end = place(side, at + 1) - size[side] as f32;
                past_the_end.max(-place(side, at))
            };
            for (texel, at) in shade.texels.iter().zip(0..) {
                let [x, y] = [at % shade.size[0], at / shade.size[0]];
                let away = farthest(0, x).max(farthest(1, y));
                let is_past = away > REACH_IN_DEVIATIONS * deviation;
                assert!(!is_past || *texel <= 1, "{texel} at {away}, {deviation}");
            }
        }
    }

    #[test]
    fn a_shade_with_no_blur_is_what_is_covered() {
        let texels: Vec<u8> = (0..24).map(|at| at * 10).collect();
        let coverage = Coverage {
            size: [6, 4],
            texels: texels.clone(),
            image_size: [6.0, 4.0],
        };
        let shade = coverage.shade(0.0);
        assert_eq!((shade.size, shade.texels), ([6, 4], texels));
        assert_eq!(shade.ends, [[0.0; 2], [1.0; 2]]);
    }

    #[test]
    fn the_more_it_is_blurred_the_fewer_texels_it_takes() {
        let count = |deviation: f32| all_covered([900, 600]).shade(deviation).texels.len();
        assert!(count(30.0) < 12_000, "{}", count(30.0));
        assert!(count(30.0) < count(8.0) && count(8.0) < count(3.0));
    }

    #[test]
    fn a_shade_of_a_large_image_still_fits_in_a_texture() {
        let shade = all_covered([4_096, 3]).shade(1.0);
        assert!(shade.size[0] <= MOST_TEXELS + 8, "{:?}", shade.size);
        let shown = drawn_smoothly(&shade, [4_096, 3], [2_000.0, 1.5]);
        assert!((100.0..=255.0).contains(&shown), "{shown}");
    }
}

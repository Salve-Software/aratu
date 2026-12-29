//! A place on the earth, and how far it is from another.

use serde::{Deserialize, Serialize};

// WGS 84, in meters.
const RADIUS_AT_EQUATOR: f64 = 6_378_137.0;
const FLATTENING: f64 = 1.0 / 298.257_223_563;
const RADIUS_AT_POLES: f64 = RADIUS_AT_EQUATOR * (1.0 - FLATTENING);
const MEAN_RADIUS: f64 = 6_371_008.8;

const MOST_TURNS: usize = 20;
const CLOSE_ENOUGH: f64 = 1e-12;

/// A place on the earth, in degrees: less than zero is south or west.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
}

impl Place {
    pub const fn new(latitude: f64, longitude: f64) -> Self {
        Self {
            latitude,
            longitude,
        }
    }

    /// Returns how many meters it is to another place, in a straight line over the ground.
    pub fn distance_to(self, other: Self) -> f64 {
        over_ellipsoid(self, other).unwrap_or_else(|| over_sphere(self, other))
    }
}

// Vincenty's inverse formula, to less than a millimeter. It does not end for some places at opposite
// sides of the earth.
fn over_ellipsoid(from: Place, to: Place) -> Option<f64> {
    let reduced = |latitude: f64| ((1.0 - FLATTENING) * latitude.to_radians().tan()).atan();
    let (sin_1, cos_1) = reduced(from.latitude).sin_cos();
    let (sin_2, cos_2) = reduced(to.latitude).sin_cos();
    let across = (to.longitude - from.longitude).to_radians();
    let mut lambda = across;
    for _ in 0..MOST_TURNS {
        let (sin_lambda, cos_lambda) = lambda.sin_cos();
        let sin_sigma = (cos_2 * sin_lambda).hypot(cos_1 * sin_2 - sin_1 * cos_2 * cos_lambda);
        if sin_sigma == 0.0 {
            return Some(0.0);
        }
        let cos_sigma = sin_1 * sin_2 + cos_1 * cos_2 * cos_lambda;
        let sigma = sin_sigma.atan2(cos_sigma);
        let sin_alpha = cos_1 * cos_2 * sin_lambda / sin_sigma;
        let cos_2_alpha = 1.0 - sin_alpha * sin_alpha;
        let is_on_equator = cos_2_alpha == 0.0;
        let middle = if is_on_equator {
            0.0
        } else {
            cos_sigma - 2.0 * sin_1 * sin_2 / cos_2_alpha
        };
        let c = FLATTENING / 16.0 * cos_2_alpha * (4.0 + FLATTENING * (4.0 - 3.0 * cos_2_alpha));
        let bend = middle + c * cos_sigma * (2.0 * middle * middle - 1.0);
        let before = lambda;
        lambda = across + (1.0 - c) * FLATTENING * sin_alpha * (sigma + c * sin_sigma * bend);
        if (lambda - before).abs() < CLOSE_ENOUGH {
            return Some(length_of(sigma, cos_2_alpha, middle));
        }
    }
    None
}

fn length_of(sigma: f64, cos_2_alpha: f64, middle: f64) -> f64 {
    let (sin_sigma, cos_sigma) = sigma.sin_cos();
    let ratio = (RADIUS_AT_EQUATOR / RADIUS_AT_POLES).powi(2) - 1.0;
    let u = cos_2_alpha * ratio;
    let a = 1.0 + u / 16_384.0 * (4_096.0 + u * (-768.0 + u * (320.0 - 175.0 * u)));
    let b = u / 1_024.0 * (256.0 + u * (-128.0 + u * (74.0 - 47.0 * u)));
    let square = middle * middle;
    let last = b / 6.0 * middle * (4.0 * sin_sigma * sin_sigma - 3.0) * (4.0 * square - 3.0);
    let bend = b * sin_sigma * (middle + b / 4.0 * (cos_sigma * (2.0 * square - 1.0) - last));
    RADIUS_AT_POLES * a * (sigma - bend)
}

fn over_sphere(from: Place, to: Place) -> f64 {
    let half = |from: f64, to: f64| ((to - from).to_radians() / 2.0).sin().powi(2);
    let cosines = from.latitude.to_radians().cos() * to.latitude.to_radians().cos();
    let chord = half(from.latitude, to.latitude) + cosines * half(from.longitude, to.longitude);
    2.0 * MEAN_RADIUS * chord.sqrt().min(1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn expect(from: Place, to: Place, meters: f64, tolerance: f64) {
        for distance in [from.distance_to(to), to.distance_to(from)] {
            assert!(
                (distance - meters).abs() < tolerance,
                "{distance} for {meters}"
            );
        }
    }

    #[test]
    fn a_line_that_was_surveyed_is_as_long() {
        let flinders_peak = Place::new(-37.951_033_416_7, 144.424_867_888_9);
        let buninyong = Place::new(-37.652_821_138_9, 143.926_495_527_8);
        expect(flinders_peak, buninyong, 54_972.271, 0.001);
    }

    #[test]
    fn a_quarter_of_the_earth_is_as_long_as_it_is() {
        let equator = Place::new(0.0, 10.0);
        expect(equator, Place::new(90.0, 0.0), 10_001_965.729, 0.001);
        expect(equator, Place::new(0.0, 11.0), 111_319.491, 0.001);
    }

    #[test]
    fn a_few_steps_and_none_are_told_apart() {
        let harbor = Place::new(-27.595_4, -48.548_0);
        assert_eq!(harbor.distance_to(harbor), 0.0);
        let next = Place::new(-27.595_41, -48.548_0);
        expect(harbor, next, 1.108, 0.001);
    }

    #[test]
    fn the_date_line_is_no_way_around_the_earth() {
        let (fiji, next) = (Place::new(-17.0, 179.99), Place::new(-17.0, -179.99));
        expect(fiji, next, 2_129.0, 2.0);
    }

    #[test]
    fn the_other_side_of_the_earth_has_a_distance_too() {
        let distance = Place::new(0.0, 0.0).distance_to(Place::new(0.5, 179.7));
        assert!(
            (19_900_000.0..20_020_000.0).contains(&distance),
            "{distance}"
        );
    }
}

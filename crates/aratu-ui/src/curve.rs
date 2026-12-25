//! Cubic Bézier curves of time.

const MAX_STEPS: u32 = 32;
const UNSEEN: f64 = 1e-7;
const LEAST_SLOPE: f64 = 1e-3;

/// How much of a change is done as its time goes by: a cubic Bézier curve, as in CSS and in
/// `CAMediaTimingFunction`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    first: [f32; 2],
    second: [f32; 2],
}

impl Curve {
    pub const LINEAR: Self = Self::new(0.0, 0.0, 1.0, 1.0);
    pub const EASE_IN: Self = Self::new(0.42, 0.0, 1.0, 1.0);
    pub const EASE_OUT: Self = Self::new(0.0, 0.0, 0.58, 1.0);
    pub const EASE_IN_OUT: Self = Self::new(0.42, 0.0, 0.58, 1.0);

    /// Creates a curve from its two control points. `x1` and `x2` are between 0 and 1.
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        assert!(
            x1 >= 0.0 && x1 <= 1.0 && x2 >= 0.0 && x2 <= 1.0,
            "the times of a curve must be between 0 and 1"
        );
        assert!(y1.is_finite() && y2.is_finite(), "a curve must be finite");
        Self {
            first: [x1, y1],
            second: [x2, y2],
        }
    }

    /// Returns how much is done after a part of the time. Both go from 0 to 1.
    pub fn at(self, part: f32) -> f32 {
        if part <= 0.0 {
            return 0.0;
        }
        if part >= 1.0 {
            return 1.0;
        }
        let ([x1, y1], [x2, y2]) = (self.first, self.second);
        if x1 == y1 && x2 == y2 {
            return part;
        }
        let along = Coordinate::new(x1, x2).solve(f64::from(part));
        Coordinate::new(y1, y2).at(along) as f32
    }

    // How much is done after a part of the time, and how much would be done in all of it at the speed
    // of that moment.
    pub(crate) fn place_and_speed(self, part: f64) -> [f64; 2] {
        let ([x1, y1], [x2, y2]) = (self.first, self.second);
        if x1 == y1 && x2 == y2 {
            return [part, 1.0];
        }
        let (time, done) = (Coordinate::new(x1, x2), Coordinate::new(y1, y2));
        let along = time.solve(part);
        [
            done.at(along),
            done.slope(along) / time.slope(along).max(LEAST_SLOPE),
        ]
    }
}

struct Coordinate {
    first: f64,
    second: f64,
}

impl Coordinate {
    fn new(first: f32, second: f32) -> Self {
        Self {
            first: f64::from(first),
            second: f64::from(second),
        }
    }

    fn at(&self, along: f64) -> f64 {
        let left = 1.0 - along;
        let controls = left * self.first + along * self.second;
        along * (3.0 * left * controls + along * along)
    }

    fn slope(&self, along: f64) -> f64 {
        let left = 1.0 - along;
        let ends = left * left * self.first + along * along * (1.0 - self.second);
        3.0 * ends + 6.0 * left * along * (self.second - self.first)
    }

    fn solve(&self, value: f64) -> f64 {
        let (mut low, mut high) = (0.0, 1.0);
        let mut along = value;
        for _ in 0..MAX_STEPS {
            let off = self.at(along) - value;
            if off.abs() < UNSEEN {
                break;
            }
            if off > 0.0 {
                high = along;
            } else {
                low = along;
            }
            let next = along - off / self.slope(along);
            along = if next > low && next < high {
                next
            } else {
                f64::midpoint(low, high)
            };
        }
        along
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_near(one: f32, other: f32) -> bool {
        (one - other).abs() < 1e-5
    }

    #[test]
    fn a_curve_starts_and_ends_with_its_change() {
        let steep = [
            Curve::new(0.0, 1.0, 0.0, 1.0),
            Curve::new(1.0, 0.0, 1.0, 0.0),
        ];
        let named = [
            Curve::LINEAR,
            Curve::EASE_IN,
            Curve::EASE_OUT,
            Curve::EASE_IN_OUT,
        ];
        for curve in named.into_iter().chain(steep) {
            assert_eq!(
                [-1.0, 0.0, 1.0, 2.0].map(|part| curve.at(part)),
                [0.0, 0.0, 1.0, 1.0]
            );
            let steps: Vec<f32> = (0..=1000_u16)
                .map(|at| curve.at(f32::from(at) / 1000.0))
                .collect();
            assert!(steps.is_sorted(), "{curve:?} never goes back");
        }
    }

    #[test]
    fn a_curve_goes_where_css_says() {
        let at = |curve: Curve| [0.25, 0.5, 0.75].map(|part| curve.at(part));
        assert_eq!(at(Curve::LINEAR), [0.25, 0.5, 0.75]);
        let expected = [
            (Curve::EASE_IN, [0.093_464_65, 0.315_356_8, 0.621_861_9]),
            (Curve::EASE_OUT, [0.378_138_13, 0.684_643_2, 0.906_535_3]),
            (Curve::EASE_IN_OUT, [0.129_161_93, 0.5, 0.870_838_07]),
        ];
        for (curve, expected) in expected {
            let found = at(curve);
            let mut pairs = found.iter().zip(expected);
            assert!(
                pairs.all(|(one, other)| is_near(*one, other)),
                "{curve:?}: {found:?}"
            );
        }
    }

    #[test]
    fn the_quadratic_curves_of_android_are_cubic_ones() {
        let (one, two) = (1.0 / 3.0, 2.0 / 3.0);
        let decelerates = Curve::new(one, two, two, 1.0);
        let accelerates = Curve::new(one, 0.0, two, one);
        for part in [0.1, 0.35, 0.5, 0.8, 0.99] {
            assert!(is_near(
                decelerates.at(part),
                1.0 - (1.0 - part) * (1.0 - part)
            ));
            assert!(is_near(accelerates.at(part), part * part));
        }
    }

    #[test]
    fn a_curve_may_go_past_its_end_and_come_back() {
        let overshoots = Curve::new(0.3, 1.6, 0.6, 1.2);
        assert!(overshoots.at(0.6) > 1.0);
        assert_eq!(overshoots.at(1.0), 1.0);
    }

    #[test]
    #[should_panic(expected = "the times of a curve must be between 0 and 1")]
    fn a_curve_cannot_go_back_in_time() {
        Curve::new(-0.1, 0.0, 1.0, 1.0);
    }
}

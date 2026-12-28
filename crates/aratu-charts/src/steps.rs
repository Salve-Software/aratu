//! Round numbers from below what is shown to above it.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Steps {
    pub(crate) low: f64,
    pub(crate) high: f64,
    pub(crate) step: f64,
}

fn round_step(least: f64) -> f64 {
    let power = 10.0_f64.powf(least.log10().floor());
    let round = [1.0, 2.0, 2.5, 5.0, 10.0].map(|part| part * power);
    let enough = |step: &f64| *step >= least * (1.0 - 1e-9);
    round.into_iter().find(enough).unwrap_or(10.0 * power)
}

impl Steps {
    // As P. S. Heckbert has it in "Nice Numbers for Graph Labels", with no more than so many steps.
    pub(crate) fn around([low, high]: [f64; 2], most: usize) -> Self {
        let most = most.max(2);
        let (low, high) = if high > low {
            (low, high)
        } else {
            let around = if low == 0.0 { 1.0 } else { low.abs() / 2.0 };
            (low - around, high + around)
        };
        let mut step = round_step((high - low) / most as f64);
        loop {
            let (first, last) = ((low / step + 1e-9).floor(), (high / step - 1e-9).ceil());
            if last - first <= most as f64 {
                return Self {
                    low: first * step,
                    high: last * step,
                    step,
                };
            }
            step = round_step(step * 1.01);
        }
    }

    pub(crate) fn inside([low, high]: [f64; 2], most: usize) -> Self {
        let step = round_step((high - low) / most as f64);
        let (first, last) = ((low / step - 1e-9).ceil(), (high / step + 1e-9).floor());
        Self {
            low: first * step,
            high: last * step,
            step,
        }
    }

    pub(crate) fn all(self) -> impl Iterator<Item = f64> {
        let count = ((self.high - self.low) / self.step).round() as usize;
        (0..=count).map(move |at| self.low + at as f64 * self.step)
    }

    pub(crate) fn decimals(self) -> u8 {
        let needs = |decimals: &u8| {
            let moved = self.step * 10.0_f64.powi((*decimals).into());
            (moved - moved.round()).abs() < 1e-6 * moved.max(1.0)
        };
        (0..=6).find(needs).unwrap_or(6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(low: f64, high: f64, most: usize) -> Vec<f64> {
        Steps::around([low, high], most).all().collect()
    }

    #[test]
    fn steps_are_round_and_hold_what_is_shown() {
        assert_eq!(
            all(0.0, 9_430.0, 5),
            [0.0, 2_000.0, 4_000.0, 6_000.0, 8_000.0, 10_000.0]
        );
        assert_eq!(all(61.2, 63.9, 4), [61.0, 62.0, 63.0, 64.0]);
        assert_eq!(all(-3.0, 8.0, 4), [-5.0, 0.0, 5.0, 10.0]);
        assert_eq!(all(0.0, 10.0, 4), [0.0, 2.5, 5.0, 7.5, 10.0]);
    }

    #[test]
    fn there_are_never_more_than_fit() {
        for most in 2..=6 {
            for turn in 1..400 {
                let (low, high) = (f64::from(turn % 7) * -13.7, f64::from(turn) * 3.33);
                let steps = Steps::around([low, high], most);
                let count = steps.all().count() - 1;
                assert!(count <= most, "{count} of {most} for {low} to {high}");
                assert!(steps.low <= low && steps.high >= high, "{steps:?}");
            }
        }
    }

    #[test]
    fn a_label_has_as_many_decimals_as_its_step() {
        let decimals = |low, high| Steps::around([low, high], 4).decimals();
        assert_eq!(
            [decimals(0.0, 1.0), decimals(0.0, 9.0), decimals(1.01, 1.03)],
            [2, 1, 3]
        );
        assert_eq!(all(5.0, 5.0, 4), [2.0, 4.0, 6.0, 8.0], "one value alone");
        assert_eq!(all(0.0, 0.0, 2), [-1.0, 0.0, 1.0]);
    }
}

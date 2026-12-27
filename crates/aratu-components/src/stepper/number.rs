//! What a stepper counts with.

use aratu_ui::localized;

/// Any integer or float, for a `stepper`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a number that a stepper counts with",
    label = "this takes a signal of an integer or a float, as `signal(2)`"
)]
pub trait Number: Copy + PartialOrd + 'static {
    #[doc(hidden)]
    const ZERO: Self;
    #[doc(hidden)]
    const ONE: Self;
    #[doc(hidden)]
    const MOST: Self;

    #[doc(hidden)]
    fn more(self, by: Self) -> Self;

    #[doc(hidden)]
    fn less(self, by: Self) -> Self;

    #[doc(hidden)]
    fn written(self, step: Self) -> String;
}

macro_rules! integers {
    ($($kind:ty),*) => {
        $(impl Number for $kind {
            const ZERO: Self = 0;
            const ONE: Self = 1;
            const MOST: Self = Self::MAX;

            fn more(self, by: Self) -> Self {
                self.saturating_add(by)
            }

            fn less(self, by: Self) -> Self {
                self.saturating_sub(by)
            }

            fn written(self, _: Self) -> String {
                localized(&self.to_string())
            }
        })*
    };
}

macro_rules! floats {
    ($($kind:ty),*) => {
        $(impl Number for $kind {
            const ZERO: Self = 0.0;
            const ONE: Self = 1.0;
            const MOST: Self = Self::MAX;

            fn more(self, by: Self) -> Self {
                let steps = self / by;
                if (steps - steps.round()).abs() < 0.001 {
                    (steps.round() + 1.0) * by
                } else {
                    self + by
                }
            }

            fn less(self, by: Self) -> Self {
                let steps = self / by;
                if (steps - steps.round()).abs() < 0.001 {
                    (steps.round() - 1.0) * by
                } else {
                    self - by
                }
            }

            fn written(self, step: Self) -> String {
                let step = step.to_string();
                let places = step.split('.').nth(1).map_or(0, str::len);
                localized(&format!("{self:.places$}"))
            }
        })*
    };
}

integers!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);
floats!(f32, f64);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tenths_do_not_add_up_to_an_error() {
        let mut value = 0.0_f32;
        for step in 1..=30 {
            value = value.more(0.1);
            assert_eq!(value.written(0.1), format!("{:.1}", f64::from(step) / 10.0));
        }
        assert_eq!(value.less(0.1), 2.9);
    }

    #[test]
    fn an_integer_stays_at_its_ends() {
        assert_eq!((250_u8.more(10), 3_u8.less(5)), (255, 0));
        assert_eq!((-3_i32).less(5), -8);
    }

    #[test]
    fn a_number_between_two_steps_keeps_its_part() {
        assert_eq!((62.3_f64.more(0.5) * 10.0).round(), 628.0);
        assert_eq!(62.0_f64.written(0.5), "62.0");
        assert_eq!(62.0_f64.written(1.0), "62");
    }
}

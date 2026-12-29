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
    const LEAST: Self;
    #[doc(hidden)]
    const MOST: Self;
    #[doc(hidden)]
    const IS_WHOLE: bool;

    // Digits, with a minus before them and a point between them at most. `None` if there is no such number.
    #[doc(hidden)]
    fn read(plain: &str) -> Option<Self>;

    #[doc(hidden)]
    fn plain(self, decimals: Option<u8>) -> String;

    #[doc(hidden)]
    fn more(self, by: Self) -> Self;

    #[doc(hidden)]
    fn less(self, by: Self) -> Self;

    #[doc(hidden)]
    fn written(self, step: Self) -> String;
}

// A sum of tenths differs from what was meant in the seventeenth digit.
const MOST_DECIMALS: usize = 9;

fn without_minus_of_zero(plain: String) -> String {
    match plain.strip_prefix('-') {
        Some(zero) if zero.bytes().all(|letter| matches!(letter, b'0' | b'.')) => zero.to_owned(),
        _ => plain,
    }
}

macro_rules! integers {
    ($($kind:ty),*) => {
        $(impl Number for $kind {
            const ZERO: Self = 0;
            const ONE: Self = 1;
            const LEAST: Self = Self::MIN;
            const MOST: Self = Self::MAX;
            const IS_WHOLE: bool = true;

            fn read(plain: &str) -> Option<Self> {
                plain.parse().ok()
            }

            fn plain(self, _: Option<u8>) -> String {
                self.to_string()
            }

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
            const LEAST: Self = Self::MIN;
            const MOST: Self = Self::MAX;
            const IS_WHOLE: bool = false;

            fn read(plain: &str) -> Option<Self> {
                plain.parse().ok().filter(|number: &Self| number.is_finite())
            }

            fn plain(self, decimals: Option<u8>) -> String {
                if !self.is_finite() {
                    return String::new();
                }
                let shortest = self.to_string();
                let part = shortest.split_once('.').map_or(0, |(_, part)| part.len());
                match decimals.map(usize::from) {
                    Some(places) => without_minus_of_zero(format!("{self:.places$}")),
                    None if part > MOST_DECIMALS => {
                        let rounded = format!("{self:.MOST_DECIMALS$}");
                        let rounded = rounded.trim_end_matches('0').trim_end_matches('.');
                        without_minus_of_zero(rounded.to_owned())
                    }
                    None => without_minus_of_zero(shortest),
                }
            }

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
    fn a_number_is_written_as_short_as_it_is_read_again() {
        assert_eq!((0.1_f64 + 0.2).plain(None), "0.3");
        assert_eq!(
            (62.3_f32.plain(None), 62.0_f64.plain(None)),
            ("62.3".into(), "62".into())
        );
        assert_eq!((-0.0_f64).plain(None), "0");
        assert_eq!(
            ((-0.001_f64).plain(Some(2)), 9.9_f64.plain(Some(2))),
            ("0.00".into(), "9.90".into())
        );
        assert_eq!(
            (f64::NAN.plain(None), f32::INFINITY.plain(Some(1))),
            (String::new(), String::new())
        );
        assert_eq!(
            (u8::read("255"), u8::read("256"), u8::read("-1")),
            (Some(255), None, None)
        );
        assert_eq!(
            (f64::read("-0012.50"), f32::read(&"9".repeat(60))),
            (Some(-12.5), None)
        );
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

//! From where to where a number may go, and what is said of one that is not there.

use std::ops::{Bound, RangeBounds, RangeFrom, RangeFull, RangeInclusive, RangeToInclusive};

use aratu_ui::{Fixed, FromSignal, Phrase, Reactive, Signal};

use super::reading::Reading;
use crate::stepper::number::Number;

/// A range of numbers for a `number_field`, or a signal or a closure that gives one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a range of `{T}` for a field",
    label = "a range ends with its last number: `1..=300`, or `0.0..` with no end",
    note = "one that changes is a closure: `move || 0..=pages.get()`"
)]
pub trait IntoNumberRange<T, Kind> {
    #[doc(hidden)]
    fn into_ends(self) -> Box<dyn Fn() -> Ends<T>>;
}

#[doc(hidden)]
pub trait NumberRange<T>: RangeBounds<T> {}

impl<T> NumberRange<T> for RangeInclusive<T> {}
impl<T> NumberRange<T> for RangeFrom<T> {}
impl<T> NumberRange<T> for RangeToInclusive<T> {}
impl<T> NumberRange<T> for RangeFull {}

impl<T: Number, R: NumberRange<T>> IntoNumberRange<T, Fixed> for R {
    fn into_ends(self) -> Box<dyn Fn() -> Ends<T>> {
        let ends = Ends::of(&self);
        Box::new(move || ends)
    }
}

impl<T: Number, R: NumberRange<T>, F: Fn() -> R + 'static> IntoNumberRange<T, Reactive> for F {
    fn into_ends(self) -> Box<dyn Fn() -> Ends<T>> {
        Box::new(move || Ends::of(&self()))
    }
}

impl<T: Number, R: NumberRange<T> + 'static> IntoNumberRange<T, FromSignal> for Signal<R> {
    fn into_ends(self) -> Box<dyn Fn() -> Ends<T>> {
        Box::new(move || self.with(Ends::of))
    }
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ends<T> {
    first: Option<T>,
    last: Option<T>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Judged<T> {
    Nothing,
    Right(T),
    Unfinished,
    Wrong,
    NotWhole,
}

impl<T: Number> Ends<T> {
    // The ends of the type are none, but for the zero of one that has no negative numbers.
    fn of(range: &impl RangeBounds<T>) -> Self {
        let number = |bound: Bound<&T>| match bound {
            Bound::Included(number) | Bound::Excluded(number) => Some(*number),
            Bound::Unbounded => None,
        };
        let first = number(range.start_bound()).filter(|first| *first > T::LEAST);
        let least = (T::LEAST == T::ZERO).then_some(T::ZERO);
        Self {
            first: first.or(least),
            last: number(range.end_bound()).filter(|last| *last < T::MOST),
        }
    }

    pub(super) fn has_negative_numbers(&self) -> bool {
        self.first.is_none_or(|first| first < T::ZERO)
    }

    pub(super) fn judge(&self, reading: Reading<T>) -> Judged<T> {
        match reading {
            Reading::Nothing => Judged::Nothing,
            Reading::Number(number) => self.judge_number(number),
            Reading::Unfinished { is_negative: true } if !self.has_negative_numbers() => {
                Judged::Wrong
            }
            Reading::Unfinished { .. } => Judged::Unfinished,
            Reading::NotWhole => Judged::NotWhole,
            Reading::Beyond | Reading::NoNumber => Judged::Wrong,
        }
    }

    // Each digit that follows takes a number away from zero, so one that is too near may still get there.
    fn judge_number(&self, number: T) -> Judged<T> {
        let is_too_small = self.first.is_some_and(|first| number < first);
        let is_too_large = self.last.is_some_and(|last| number > last);
        let may_get_there = if number < T::ZERO {
            is_too_large
        } else {
            is_too_small
        };
        match (is_too_small || is_too_large, may_get_there) {
            (false, _) => Judged::Right(number),
            (true, true) => Judged::Unfinished,
            (true, false) => Judged::Wrong,
        }
    }

    pub(super) fn words(&self, written: impl Fn(T) -> String) -> String {
        match (self.first.map(&written), self.last.map(&written)) {
            (Some(first), Some(last)) => Phrase::EnterNumberFromTo.with(&[&first, &last]),
            (Some(first), None) => Phrase::EnterNumberFrom.with(&[&first]),
            (None, Some(last)) => Phrase::EnterNumberUpTo.with(&[&last]),
            (None, None) => Phrase::EnterNumber.text().to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judged<T: Number>(range: impl NumberRange<T>, number: T) -> Judged<T> {
        Ends::of(&range).judge(Reading::Number(number))
    }

    #[test]
    fn a_number_that_may_get_there_with_more_digits_is_not_wrong_yet() {
        assert_eq!(judged(10..=200, 1), Judged::Unfinished);
        assert_eq!(judged(10..=200, 12), Judged::Right(12));
        assert_eq!(judged(10..=200, 201), Judged::Wrong);
        assert_eq!(judged(10..=200, -1), Judged::Wrong);
        assert_eq!(judged(-50..=-10, -1), Judged::Unfinished);
        assert_eq!(judged(-50..=-10, -51), Judged::Wrong);
        assert_eq!(judged(-50..=-10, 5), Judged::Wrong);
        assert_eq!(judged(0.5..=1.5, 0.0), Judged::Unfinished);
    }

    #[test]
    fn a_minus_begins_a_number_only_where_there_are_such_numbers() {
        fn judged<T: Number>(range: impl NumberRange<T>) -> Judged<T> {
            Ends::of(&range).judge(Reading::Unfinished { is_negative: true })
        }
        assert_eq!(judged(-10..=40), Judged::Unfinished);
        assert_eq!(judged::<i32>(..), Judged::Unfinished);
        assert_eq!(judged(0..=40), Judged::Wrong);
        assert_eq!(judged::<u8>(..), Judged::Wrong);
    }

    #[test]
    fn only_the_ends_that_a_range_has_are_told() {
        fn words<T: Number>(range: impl NumberRange<T>) -> String {
            Ends::of(&range).words(|number| number.plain(None))
        }
        assert_eq!(words(1..=300), "Enter a number from 1 to 300");
        assert_eq!(words(1_u32..=u32::MAX), "Enter a number of 1 or more");
        assert_eq!(words(0.5_f64..), "Enter a number of 0.5 or more");
        assert_eq!(words(..=40), "Enter a number of 40 or less");
        assert_eq!(words::<i64>(..), "Enter a number");
        assert_eq!(words::<u8>(..), "Enter a number of 0 or more");
    }
}

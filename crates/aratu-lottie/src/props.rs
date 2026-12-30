//! Animated values: keyframes, and the easing between them.

use std::borrow::Cow;

use aratu_ui::Curve;
use aratu_vector::Point;

use crate::bezier::{Bezier, Corner, Segment, mix, part_at};

#[derive(Clone, Debug)]
pub(crate) enum Prop<T> {
    Still(T),
    Keys(Vec<Key<T>>),
}

#[derive(Clone, Debug)]
pub(crate) struct Key<T> {
    pub(crate) time: f32,
    pub(crate) value: T,
    pub(crate) pace: Pace,
}

#[derive(Clone, Debug)]
pub(crate) enum Pace {
    Holds,
    Eased(Curve),
    EasedByAxis([Curve; 2]),
    Along(Curve, Box<Way>),
}

#[derive(Clone, Debug)]
pub(crate) struct Way {
    segment: Segment,
    lengths: [f32; 16],
}

impl Way {
    pub(crate) fn new(segment: Segment) -> Self {
        let lengths = segment.lengths();
        Self { segment, lengths }
    }

    fn parameter(&self, part: f32) -> f32 {
        let whole = self.lengths[self.lengths.len() - 1];
        part_at(&self.lengths, whole * part.clamp(0.0, 1.0))
    }

    fn at(&self, part: f32) -> Point {
        let [from, .., to] = self.segment.0;
        if (0.0..=1.0).contains(&part) {
            self.segment.at(self.parameter(part))
        } else {
            mix(from, to, part)
        }
    }
}

pub(crate) trait Between: Clone + PartialEq {
    fn between(&self, to: &Self, part: [f32; 2]) -> Self;

    fn along(way: &Way, part: f32) -> Option<Self> {
        let _ = (way, part);
        None
    }
}

fn number_between(from: f32, to: f32, part: f32) -> f32 {
    from + (to - from) * part
}

impl Between for f32 {
    fn between(&self, to: &Self, [part, _]: [f32; 2]) -> Self {
        number_between(*self, *to, part)
    }
}

impl Between for Point {
    fn between(&self, to: &Self, part: [f32; 2]) -> Self {
        [0, 1].map(|axis| number_between(self[axis], to[axis], part[axis]))
    }

    fn along(way: &Way, part: f32) -> Option<Self> {
        Some(way.at(part))
    }
}

impl Between for [f32; 3] {
    fn between(&self, to: &Self, [part, _]: [f32; 2]) -> Self {
        [0, 1, 2].map(|channel| number_between(self[channel], to[channel], part))
    }
}

impl Between for Vec<f32> {
    fn between(&self, to: &Self, [part, _]: [f32; 2]) -> Self {
        let pairs = self.iter().zip(to);
        pairs
            .map(|(from, to)| number_between(*from, *to, part))
            .collect()
    }
}

impl Between for Bezier {
    fn between(&self, to: &Self, [part, _]: [f32; 2]) -> Self {
        let corners = self.corners.iter().zip(&to.corners);
        let corners = corners.map(|(from, to)| Corner {
            at: mix(from.at, to.at, part),
            before: mix(from.before, to.before, part),
            after: mix(from.after, to.after, part),
        });
        Self {
            corners: corners.collect(),
            is_closed: self.is_closed,
        }
    }
}

impl<T: Between> Prop<T> {
    pub(crate) fn at(&self, time: f32) -> Cow<'_, T> {
        let keys = match self {
            Self::Still(value) => return Cow::Borrowed(value),
            Self::Keys(keys) => keys,
        };
        let after = keys.partition_point(|key| key.time <= time);
        let from = &keys[after.saturating_sub(1)];
        let Some(to) = keys.get(after).filter(|_| after > 0) else {
            return Cow::Borrowed(&from.value);
        };
        let part = (time - from.time) / (to.time - from.time);
        let parts = match &from.pace {
            Pace::Holds => return Cow::Borrowed(&from.value),
            Pace::Eased(curve) => [curve.at(part); 2],
            Pace::EasedByAxis(curves) => curves.map(|curve| curve.at(part)),
            Pace::Along(curve, way) => {
                let part = curve.at(part);
                if let Some(value) = T::along(way, part) {
                    return Cow::Owned(value);
                }
                [part; 2]
            }
        };
        Cow::Owned(from.value.between(&to.value, parts))
    }

    pub(crate) fn is_still(&self, [from, to]: [f32; 2]) -> bool {
        let Self::Keys(keys) = self else {
            return true;
        };
        let first = keys
            .partition_point(|key| key.time <= from)
            .saturating_sub(1);
        let ends = keys[first..].iter().zip(keys[first..].iter().skip(1));
        let mut passed = ends.take_while(|(key, _)| key.time < to);
        passed.all(|(key, next)| {
            let is_reached = next.time <= to || !matches!(key.pace, Pace::Holds);
            let goes_around = matches!(key.pace, Pace::Along(..));
            !is_reached || key.value == next.value && !goes_around
        })
    }

    pub(crate) fn map<U>(self, change: impl Fn(T) -> U) -> Prop<U> {
        match self {
            Self::Still(value) => Prop::Still(change(value)),
            Self::Keys(keys) => Prop::Keys(
                keys.into_iter()
                    .map(|Key { time, value, pace }| Key {
                        time,
                        value: change(value),
                        pace,
                    })
                    .collect(),
            ),
        }
    }
}

impl<T: Between + Copy> Prop<T> {
    pub(crate) fn value(&self, time: f32) -> T {
        *self.at(time)
    }
}

impl Prop<Point> {
    pub(crate) fn heading(&self, time: f32) -> Option<f32> {
        const STEP: f32 = 0.01;
        let Self::Keys(keys) = self else {
            return None;
        };
        let (first, last) = (keys.first()?.time, keys.last()?.time);
        let time = time.clamp(first, last);
        let from = (time - STEP).max(first);
        let [ahead, behind] = [(time + STEP).min(last), from].map(|time| self.value(time));
        let [across, down] = [0, 1].map(|axis| ahead[axis] - behind[axis]);
        (across != 0.0 || down != 0.0).then(|| down.atan2(across))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys<T>(values: impl IntoIterator<Item = (f32, T, Pace)>) -> Prop<T> {
        let keys = values
            .into_iter()
            .map(|(time, value, pace)| Key { time, value, pace });
        Prop::Keys(keys.collect())
    }

    const EVEN: Pace = Pace::Eased(Curve::LINEAR);

    #[test]
    fn a_value_goes_from_key_to_key_and_rests_around_them() {
        let tide = keys([
            (10.0, 0.0, EVEN),
            (20.0, 5.0, Pace::Holds),
            (30.0, 9.0, EVEN),
        ]);
        let at = [0.0, 10.0, 14.0, 20.0, 29.9, 30.0, 99.0].map(|time| tide.value(time));
        assert_eq!(at, [0.0, 0.0, 2.0, 5.0, 5.0, 9.0, 9.0]);
        for (range, is_still) in [
            ([0.0, 10.0], true),
            ([0.0, 11.0], false),
            ([20.0, 29.0], true),
            ([20.0, 30.0], false),
            ([30.0, 99.0], true),
        ] {
            assert_eq!(tide.is_still(range), is_still, "{range:?}");
        }
    }

    #[test]
    fn of_two_keys_at_one_time_the_second_counts_from_then_on() {
        let jump = keys([
            (0.0, 0.0, EVEN),
            (10.0, 4.0, EVEN),
            (10.0, 8.0, EVEN),
            (20.0, 8.0, EVEN),
        ]);
        let at = [5.0, 9.99, 10.0, 15.0].map(|time| jump.value(time));
        assert!((at[1] - 4.0).abs() < 0.01);
        assert_eq!([at[0], at[2], at[3]], [2.0, 8.0, 8.0]);
    }

    #[test]
    fn a_way_is_followed_by_its_length() {
        let segment = Segment([[0.0, 0.0], [0.0, 0.0], [0.0, 60.0], [60.0, 60.0]]);
        let pace = Pace::Along(Curve::LINEAR, Box::new(Way::new(segment)));
        let boat = keys([(0.0, [0.0, 0.0], pace), (100.0, [60.0, 60.0], EVEN)]);
        let places: Vec<Point> = (0..=20).map(|at| boat.value(at as f32 * 5.0)).collect();
        let steps: Vec<f32> = places
            .windows(2)
            .map(|ends| crate::bezier::distance(ends[0], ends[1]))
            .collect();
        let (least, most) = steps
            .iter()
            .fold((f32::MAX, 0.0_f32), |(least, most), step| {
                (least.min(*step), most.max(*step))
            });
        assert!(most / least < 1.1, "{steps:?}");
        let end = boat.heading(100.0).expect("a way");
        assert!(end.abs() < 0.1, "it ends to the right: {end}");
    }
}

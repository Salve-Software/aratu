//! How long ago something was, or how soon it will be.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_reactive::{Signal, is_tracking, signal, unowned};

use super::{english, with};
#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::tape::fact;
use crate::timer::{self, Timer};
use crate::{Date, Moment, clock};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const JUST_NOW: i64 = 45;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Unit {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Second => "second",
            Self::Minute => "minute",
            Self::Hour => "hour",
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
        }
    }
}

thread_local! {
    static PASSED: Signal<u32> = unowned(|| signal(0));
    static NEXT: Cell<Option<(Instant, Timer)>> = const { Cell::new(None) };
}

impl Moment {
    /// Writes how far it is from now: "3 minutes ago", "Yesterday", "2 weeks ago" or "In 1 hour". Reactive:
    /// what reads it goes on as time passes.
    pub fn written_from_now(self) -> String {
        let seconds = (self.unix_millis() - Self::now().unix_millis()).div_euclid(1_000);
        let (far, sign) = (seconds.abs(), if seconds < 0 { -1 } else { 1 });
        let (count, unit, step) = match far {
            0..JUST_NOW => (0, Unit::Second, JUST_NOW),
            JUST_NOW..HOUR => ((far / MINUTE).max(1), Unit::Minute, MINUTE),
            HOUR..DAY => (far / HOUR, Unit::Hour, HOUR),
            _ => return written_in_days(self.date()),
        };
        if is_tracking() {
            let lasts = if seconds > 0 {
                far % step + 1
            } else {
                step - far % step
            };
            follow_after(Duration::from_secs(lasts.unsigned_abs()));
        }
        written(count as i32 * sign, unit)
    }
}

fn written_in_days(day: Date) -> String {
    let days = day.days_since_epoch() - Date::today().days_since_epoch();
    let (count, unit) = match days.abs() {
        0..7 => (days, Unit::Day),
        7..30 => (days / 7, Unit::Week),
        30..365 => (days / 30, Unit::Month),
        _ => (days / 365, Unit::Year),
    };
    written(count, unit)
}

pub(super) fn written(count: i32, unit: Unit) -> String {
    let known = with(|writer| {
        if let Some(known) = writer.distances.get(&(unit, count)) {
            return Rc::clone(known);
        }
        let system = |tag: Option<&str>| {
            fact(
                || format!("in {count} {}, {tag:?}", unit.name()),
                || aratu_shell::written::relative_time(count, unit.name(), tag),
            )
        };
        let distance = writer.ask(system, || english::distance(count, unit));
        let distance: Rc<str> = distance.into();
        writer.distances.insert((unit, count), Rc::clone(&distance));
        distance
    });
    known.to_string()
}

fn follow_after(wait: Duration) {
    PASSED.with(|passed| passed.get());
    let at = clock::now() + wait;
    let next = NEXT.take();
    if next.as_ref().is_some_and(|(next, _)| *next <= at) {
        return NEXT.set(next);
    }
    if let Some((_, later)) = next {
        later.cancel();
    }
    NEXT.set(Some((at, timer::at(at, tell))));
}

fn tell() {
    NEXT.set(None);
    PASSED.with(|passed| passed.update(|times| *times = times.wrapping_add(1)));
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&NEXT, None);
}

pub(crate) fn forget() {
    NEXT.set(None);
}

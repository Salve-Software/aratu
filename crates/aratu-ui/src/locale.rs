//! The language, the region and the clock of the user.

use std::cell::{Cell, RefCell};
use std::time::Instant;

pub use aratu_shell::{LocalTime, Locale};

use crate::{Date, Time, clock};

const DAY_SECONDS: i64 = 86_400;
// 2026-01-15, 10:00.
const START_OF_TEST: i64 = 20_468 * DAY_SECONDS + 10 * 3_600;

// What the clock of the user showed at an instant, in seconds since 1970.
#[derive(Clone, Copy)]
struct Reading {
    seconds: i64,
    at: Instant,
}

thread_local! {
    static OF_TEST: RefCell<Option<Locale>> = const { RefCell::new(None) };
    static CLOCK_OF_TEST: Cell<Option<Reading>> = const { Cell::new(None) };
}

pub(crate) fn set_in_test(locale: Locale) {
    OF_TEST.set(Some(locale));
}

/// Returns how dates and times are written for the user. In a headless app it is the default, in
/// English, until `Headless::set_locale` says another.
pub fn locale() -> Locale {
    if clock::is_overridden() {
        OF_TEST.with_borrow(Clone::clone).unwrap_or_default()
    } else {
        aratu_shell::locale()
    }
}

pub(crate) fn start_clock_of_test() {
    set_clock_of_test(START_OF_TEST);
}

pub(crate) fn set_local_time_of_test(day: Date, time: Time) {
    let minutes = i64::from(time.hour()) * 60 + i64::from(time.minute());
    set_clock_of_test(i64::from(day.days_since_epoch()) * DAY_SECONDS + minutes * 60);
}

fn set_clock_of_test(seconds: i64) {
    let at = clock::now();
    CLOCK_OF_TEST.set(Some(Reading { seconds, at }));
}

fn local_time_of_test() -> LocalTime {
    let seconds = CLOCK_OF_TEST.get().map_or(START_OF_TEST, |shown| {
        let since = clock::now().saturating_duration_since(shown.at);
        shown.seconds + since.as_secs() as i64
    });
    let day = Date::from_days_since_epoch(seconds.div_euclid(DAY_SECONDS) as i32);
    let seconds = seconds.rem_euclid(DAY_SECONDS);
    LocalTime {
        year: day.year(),
        month: day.month(),
        day: day.day(),
        hour: (seconds / 3_600) as u8,
        minute: (seconds / 60 % 60) as u8,
        second: (seconds % 60) as u8,
    }
}

/// Returns the date and the time on the clock of the user. A headless app opens on 2026-01-15 at
/// 10:00, and `Headless::set_local_time` changes that.
pub fn local_time() -> LocalTime {
    if clock::is_overridden() {
        local_time_of_test()
    } else {
        aratu_shell::local_time()
    }
}

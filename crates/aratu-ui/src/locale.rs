//! The language, the region and the clock of the user.

use std::cell::{Cell, RefCell};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub use aratu_shell::{LocalTime, Locale};

use crate::language::user;
use crate::tape::{self, fact, fact_of_now};
use crate::{Date, Time, clock, place};

const DAY_SECONDS: i64 = 86_400;
const LEAST_SECONDS_WITH_AN_OFFSET: i64 = 900;
// 2026-01-15, 10:00.
const START_OF_TEST: i64 = 20_468 * DAY_SECONDS + 10 * 3_600;
const ZONE_OF_TEST: &str = "UTC";

// What the clock of the user showed at an instant, in milliseconds since 1970.
#[derive(Clone, Copy)]
struct Reading {
    millis: i64,
    at: Instant,
}

thread_local! {
    static CLOCK_OF_TEST: Cell<Option<Reading>> = const { Cell::new(None) };
    static OFFSET_OF_TEST: Cell<i32> = const { Cell::new(0) };
    static NAME_OF_TEST: RefCell<String> = RefCell::new(ZONE_OF_TEST.into());
    static TIME_APART: Cell<Option<i64>> = const { Cell::new(None) };
}

pub(crate) fn set_time_apart(unix_millis: Option<i64>) {
    TIME_APART.set(unix_millis);
}

/// Returns how dates and times are written for the user, in the language of the app if it told which it
/// has. In a test it is English, until `Headless::set_locale` says another.
pub fn locale() -> Locale {
    user::with_locale(Clone::clone)
}

/// Returns the name of the time zone of the user, as `America/Sao_Paulo`, for a server or for a crate that has
/// all zones. What reads it follows the phone to another one.
pub fn time_zone() -> String {
    place::zone()
}

pub(crate) fn start_clock_of_test() {
    OFFSET_OF_TEST.set(0);
    NAME_OF_TEST.set(ZONE_OF_TEST.into());
    set_clock_of_test(START_OF_TEST * 1_000);
}

pub(crate) fn set_time_zone_of_test(name: &str, seconds: i32) {
    NAME_OF_TEST.set(name.into());
    let by = seconds - OFFSET_OF_TEST.replace(seconds);
    set_clock_of_test(millis_shown_in_test() + i64::from(by) * 1_000);
}

pub(crate) fn set_local_time_of_test(day: Date, time: Time) {
    let minutes = i64::from(time.hour()) * 60 + i64::from(time.minute());
    let seconds = i64::from(day.days_since_epoch()) * DAY_SECONDS + minutes * 60;
    set_clock_of_test(seconds * 1_000);
}

pub(crate) struct ClockOfTest {
    millis: i64,
    offset: i32,
    zone: String,
}

pub(crate) fn clock_of_test() -> ClockOfTest {
    ClockOfTest {
        millis: millis_shown_in_test(),
        offset: OFFSET_OF_TEST.get(),
        zone: NAME_OF_TEST.with_borrow(Clone::clone),
    }
}

pub(crate) fn set_clock_of_test_as(shown: ClockOfTest) {
    OFFSET_OF_TEST.set(shown.offset);
    NAME_OF_TEST.set(shown.zone);
    set_clock_of_test(shown.millis);
}

pub(crate) fn clock_for_work() -> Option<ClockOfTest> {
    (clock::is_of_test() && !tape::is_taped()).then(clock_of_test)
}

pub(crate) fn set_clock_for_work(shown: Option<ClockOfTest>) {
    TIME_APART.set(
        shown
            .as_ref()
            .map(|shown| shown.millis - i64::from(shown.offset) * 1_000),
    );
    if let Some(shown) = shown {
        OFFSET_OF_TEST.set(shown.offset);
        NAME_OF_TEST.set(shown.zone);
    }
}

fn set_clock_of_test(millis: i64) {
    let at = clock::now();
    CLOCK_OF_TEST.set(Some(Reading { millis, at }));
}

fn millis_shown_in_test() -> i64 {
    CLOCK_OF_TEST.get().map_or(START_OF_TEST * 1_000, |shown| {
        let since = clock::now().saturating_duration_since(shown.at);
        shown.millis + since.as_millis() as i64
    })
}

fn is_of_test_or_before_its_app() -> bool {
    clock::is_of_test()
        || !tape::is_taped() && (user::is_at_work_for_test() || user::is_test_program())
}

fn local_time_at(seconds: i64) -> LocalTime {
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

pub(crate) fn utc_offset_at(seconds: i64) -> i32 {
    if is_of_test_or_before_its_app() {
        OFFSET_OF_TEST.get()
    } else {
        let part_of_a_day = seconds.div_euclid(LEAST_SECONDS_WITH_AN_OFFSET);
        let question = || format!("UTC offset {part_of_a_day}");
        fact(question, || aratu_shell::utc_offset_at(seconds))
    }
}

pub(crate) fn name_of_time_zone() -> String {
    if is_of_test_or_before_its_app() {
        NAME_OF_TEST.with_borrow(Clone::clone)
    } else {
        fact(|| "time zone".into(), aratu_shell::time_zone)
    }
}

pub(crate) fn unix_millis() -> i64 {
    if let Some(time) = TIME_APART.get() {
        return time;
    }
    if is_of_test_or_before_its_app() {
        return millis_shown_in_test() - i64::from(OFFSET_OF_TEST.get()) * 1_000;
    }
    if let Some(taped) = tape::unix_millis() {
        return taped;
    }
    fact_of_now("time", || {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        since.unwrap_or_default().as_millis() as i64
    })
}

/// Returns the date and the time on the clock of the user. A headless app opens on 2026-01-15 at
/// 10:00, and `Headless::set_local_time` changes that.
pub fn local_time() -> LocalTime {
    let is_apart = TIME_APART.get().is_some();
    if is_of_test_or_before_its_app() && !is_apart {
        local_time_at(millis_shown_in_test().div_euclid(1_000))
    } else if is_apart || tape::is_taped() {
        let now = unix_millis().div_euclid(1_000);
        local_time_at(now + i64::from(utc_offset_at(now)))
    } else {
        aratu_shell::local_time()
    }
}

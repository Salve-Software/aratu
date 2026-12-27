//! The language, the region and the clock of the user.

use std::cell::{Cell, OnceCell, RefCell};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub use aratu_shell::{LocalTime, Locale};

use crate::{Date, Time, clock, language};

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
    static READ: RefCell<OnceCell<Locale>> = const { RefCell::new(OnceCell::new()) };
    static CLOCK_OF_TEST: Cell<Option<Reading>> = const { Cell::new(None) };
    static OFFSET_OF_TEST: Cell<i32> = const { Cell::new(0) };
}

pub(crate) fn set_in_test(locale: Locale) {
    OF_TEST.set(Some(locale));
    language::forget();
    forget_read();
}

/// Returns how dates and times are written for the user, in the language of the app if it told which it
/// has. In a headless app it is English, until `Headless::set_locale` says another.
pub fn locale() -> Locale {
    with(Clone::clone)
}

pub(crate) fn with<R>(read: impl FnOnce(&Locale) -> R) -> R {
    READ.with_borrow(|known| read(known.get_or_init(read_locale)))
}

pub(crate) fn forget_read() {
    READ.take();
}

fn of_user() -> Locale {
    if clock::is_overridden() {
        OF_TEST.with_borrow(Clone::clone).unwrap_or_default()
    } else {
        aratu_shell::locale()
    }
}

pub(crate) fn languages_of_user() -> Vec<String> {
    if clock::is_overridden() {
        vec![of_user().tag]
    } else {
        aratu_shell::languages_of_user()
    }
}

fn read_locale() -> Locale {
    let of_user = of_user();
    match language::tag_of_app() {
        Some(tag) if !language::is_written_alike(&tag, &of_user.tag) => Locale {
            first_weekday: of_user.first_weekday,
            uses_24_hours: of_user.uses_24_hours,
            ..Locale::from(&*tag)
        },
        _ => of_user,
    }
}

pub(crate) fn start_clock_of_test() {
    OFFSET_OF_TEST.set(0);
    set_clock_of_test(START_OF_TEST);
}

pub(crate) fn set_utc_offset_of_test(seconds: i32) {
    let by = seconds - OFFSET_OF_TEST.replace(seconds);
    set_clock_of_test(millis_shown_in_test().div_euclid(1_000) + i64::from(by));
}

pub(crate) fn set_local_time_of_test(day: Date, time: Time) {
    let minutes = i64::from(time.hour()) * 60 + i64::from(time.minute());
    set_clock_of_test(i64::from(day.days_since_epoch()) * DAY_SECONDS + minutes * 60);
}

fn set_clock_of_test(seconds: i64) {
    let at = clock::now();
    CLOCK_OF_TEST.set(Some(Reading { seconds, at }));
}

fn millis_shown_in_test() -> i64 {
    CLOCK_OF_TEST.get().map_or(START_OF_TEST * 1_000, |shown| {
        let since = clock::now().saturating_duration_since(shown.at);
        shown.seconds * 1_000 + since.as_millis() as i64
    })
}

fn local_time_of_test() -> LocalTime {
    let seconds = millis_shown_in_test().div_euclid(1_000);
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
    if clock::is_overridden() {
        OFFSET_OF_TEST.get()
    } else {
        aratu_shell::utc_offset_at(seconds)
    }
}

pub(crate) fn unix_millis() -> i64 {
    if clock::is_overridden() {
        return millis_shown_in_test() - i64::from(OFFSET_OF_TEST.get()) * 1_000;
    }
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_millis() as i64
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

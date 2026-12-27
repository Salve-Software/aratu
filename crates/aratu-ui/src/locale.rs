//! The language, the region and the clock of the user.

use std::cell::RefCell;

pub use aratu_shell::{LocalTime, Locale};

use crate::clock;

const TEST_TIME: LocalTime = LocalTime {
    year: 2026,
    month: 1,
    day: 15,
    hour: 10,
    minute: 0,
    second: 0,
};

thread_local! {
    static OF_TEST: RefCell<Option<Locale>> = const { RefCell::new(None) };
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

/// Returns the date and the time on the clock of the user. In a headless app it is always
/// 2026-01-15, 10:00.
pub fn local_time() -> LocalTime {
    if clock::is_overridden() {
        TEST_TIME
    } else {
        aratu_shell::local_time()
    }
}

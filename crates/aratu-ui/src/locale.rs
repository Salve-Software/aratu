//! The language, the region and the clock of the user.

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

/// Returns how dates and times are written for the user. In a headless app it is the default, in
/// English.
pub fn locale() -> Locale {
    if clock::is_overridden() {
        Locale::default()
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

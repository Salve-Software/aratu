//! What the user may keep in their calendar.

use std::cell::Cell;

#[cfg(target_os = "ios")]
use aratu_ui::Time;
use aratu_ui::{Date, Headless, Moment, ReplySender, ask_outside, on_test_phone, step};

use crate::platform;

/// An appointment for the calendar of the user. Nothing happens until `add`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct Appointment {
    pub(crate) title: String,
    pub(crate) place: String,
    pub(crate) notes: String,
    pub(crate) time: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Span {
    Hours(Moment, Moment),
    Days(Date, Date),
}

#[derive(Default)]
struct Kept(Vec<Appointment>);

thread_local! {
    static IS_KEPT: Cell<bool> = const { Cell::new(true) };
}

impl Appointment {
    pub fn new(title: impl Into<String>, begins: Moment, ends: Moment) -> Self {
        Self::during(title.into(), Span::Hours(begins, ends))
    }

    /// For all of a day, or of the days until the last one.
    pub fn on_days(title: impl Into<String>, first: Date, last: Date) -> Self {
        Self::during(title.into(), Span::Days(first, last))
    }

    fn during(title: String, time: Span) -> Self {
        Self {
            title,
            place: String::new(),
            notes: String::new(),
            time,
        }
    }

    pub fn place(mut self, place: impl Into<String>) -> Self {
        self.place = place.into();
        self
    }

    pub fn notes(mut self, notes: impl Into<String>) -> Self {
        self.notes = notes.into();
        self
    }

    /// Shows it in the calendar of the user, who may change it before they keep it. Returns `false` if they did not,
    /// which Android does not tell, or if nothing could show it, as on an iPhone before iOS 17.
    pub async fn add(self) -> bool {
        let add = |sender: ReplySender<bool>| {
            if Headless::is_running() {
                sender.send(keep_in_test(self));
            } else {
                platform::add_to_calendar(&self, sender);
            }
        };
        step(|| async {
            ask_outside("add to the calendar", add)
                .await
                .unwrap_or(false)
        })
        .await
    }
}

/// Returns the appointments that the user of a headless app kept, in order, for tests.
pub fn appointments() -> Vec<Appointment> {
    on_test_phone(|Kept(all)| all.clone())
}

/// Sets whether the user of a headless app keeps an appointment, for tests. At first they do.
pub fn keep_appointments(are_kept: bool) {
    IS_KEPT.set(are_kept);
}

fn keep_in_test(appointment: Appointment) -> bool {
    let is_kept = IS_KEPT.get();
    if is_kept {
        on_test_phone(|Kept(all)| all.push(appointment));
    }
    is_kept
}

impl Span {
    // An iPhone has the last day by any moment of it.
    #[cfg(target_os = "ios")]
    pub(crate) fn moments(self) -> [Moment; 2] {
        match self {
            Self::Hours(begins, ends) => [begins, ends],
            Self::Days(first, last) => {
                let midnight = Time::new(0, 0).unwrap_or_else(Time::now);
                [first, last].map(|day| Moment::at(day, midnight))
            }
        }
    }

    // Android has days by their midnights in UTC, up to the one after the last.
    #[cfg(target_os = "android")]
    pub(crate) fn unix_millis(self) -> [i64; 2] {
        const DAY: i64 = 24 * 60 * 60 * 1_000;
        match self {
            Self::Hours(begins, ends) => [begins, ends].map(Moment::unix_millis),
            Self::Days(first, last) => {
                [first, last.add_days(1)].map(|day| i64::from(day.days_since_epoch()) * DAY)
            }
        }
    }
}

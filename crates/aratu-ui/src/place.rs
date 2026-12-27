//! Tells what shows a moment that the phone was taken to a place with other clocks.

use std::cell::Cell;

use aratu_reactive::{Signal, signal, unowned};

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::locale::{unix_millis, utc_offset_at};

const HALF_A_YEAR: i64 = 182 * 86_400;

// By how far its clocks are from UTC now, and with the other time of the year.
type Place = [i32; 2];

thread_local! {
    static IS_READ: Cell<bool> = const { Cell::new(false) };
    static LAST_TOLD: Signal<Place> = unowned(|| signal(here()));
}

fn here() -> Place {
    let now = unix_millis().div_euclid(1_000);
    [now, now + HALF_A_YEAR].map(utc_offset_at)
}

pub(crate) fn follow() {
    if !IS_READ.replace(true) {
        LAST_TOLD.with(|place| place.set_untracked(here()));
    }
    LAST_TOLD.with(|place| place.get());
}

pub(crate) fn tell_if_it_is_another() {
    if IS_READ.get() {
        let now = here();
        LAST_TOLD.with(|last| {
            if last.get_untracked() != now {
                last.set(now);
            }
        });
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&IS_READ, false);
}

pub(crate) fn forget() {
    IS_READ.set(false);
}

//! Tells what reads the day of today that another one has begun: at midnight, or as soon as the app is
//! used again after a night in which the device slept.

use std::cell::Cell;
use std::time::Duration;

use aratu_reactive::{Signal, signal, unowned};

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::locale::local_time;
use crate::timer::Timer;
use crate::{Date, clock, clocks, timer};

const DAY_SECONDS: u64 = 86_400;

thread_local! {
    static IS_READ: Cell<bool> = const { Cell::new(false) };
    static LAST_TOLD: Signal<Date> = unowned(|| signal(local_time().into()));
    static MIDNIGHT: Cell<Option<Timer>> = const { Cell::new(None) };
}

pub(crate) fn follow() {
    if !IS_READ.replace(true) {
        LAST_TOLD.with(|day| day.set_untracked(local_time().into()));
        wait_for_midnight();
        clocks::follow();
    }
    LAST_TOLD.with(|day| day.get());
}

fn wait_for_midnight() {
    let now = local_time();
    let [hour, minute, second] = [now.hour, now.minute, now.second].map(u64::from);
    let left = DAY_SECONDS.saturating_sub((hour * 60 + minute) * 60 + second);
    let midnight = clock::now() + Duration::from_secs(left.max(1));
    MIDNIGHT.set(Some(timer::at(midnight, look_at_the_clock)));
}

// A clock that was changed, or that went on while the device slept, has its midnight at another
// moment.
pub(crate) fn look_at_the_clock() {
    if IS_READ.get() {
        if let Some(midnight) = MIDNIGHT.take() {
            midnight.cancel();
        }
        wait_for_midnight();
        tell_if_another_began();
    }
}

pub(crate) fn tell_if_another_began() {
    if IS_READ.get() {
        let today = Date::from(local_time());
        LAST_TOLD.with(|last| {
            if last.get_untracked() != today {
                last.set(today);
            }
        });
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&IS_READ, false);
    kept.cell(&MIDNIGHT, None);
}

pub(crate) fn forget() {
    IS_READ.set(false);
    MIDNIGHT.set(None);
}

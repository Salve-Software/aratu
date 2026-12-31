//! Tells what shows a moment that the phone was taken to a place with other clocks.

use std::cell::{Cell, RefCell};

use aratu_reactive::{Signal, is_tracking, signal, unowned};

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::clocks;
use crate::locale::{name_of_time_zone, unix_millis, utc_offset_at};

const HALF_A_YEAR: i64 = 182 * 86_400;

// By how far its clocks are from UTC now, and with the other time of the year.
type Clocks = [i32; 2];

thread_local! {
    static IS_READ: Cell<bool> = const { Cell::new(false) };
    static LAST_TOLD: Signal<(Clocks, Option<String>)> = unowned(|| signal(here(false)));
    static NAMED: RefCell<Option<(Clocks, String)>> = const { RefCell::new(None) };
}

fn clocks() -> Clocks {
    let now = unix_millis().div_euclid(1_000);
    [now, now + HALF_A_YEAR].map(utc_offset_at)
}

fn here(is_named: bool) -> (Clocks, Option<String>) {
    (clocks(), is_named.then(name))
}

// An iPhone takes 0.1 ms to tell it, so it is asked again only if its clocks are others.
fn name() -> String {
    let now = clocks();
    let known = NAMED.take().filter(|(clocks, _)| *clocks == now);
    let (_, name) = known.unwrap_or_else(|| (now, name_of_time_zone()));
    NAMED.set(Some((now, name.clone())));
    name
}

pub(crate) fn zone() -> String {
    let zone = name();
    if is_tracking() {
        follow();
    }
    zone
}

pub(crate) fn follow() {
    if !IS_READ.replace(true) {
        let is_named = NAMED.with_borrow(Option::is_some);
        LAST_TOLD.with(|place| place.set_untracked(here(is_named)));
        clocks::follow();
    }
    LAST_TOLD.with(|place| place.with(|_| ()));
}

pub(crate) fn tell_if_it_is_another() {
    let was_named = NAMED.take().is_some();
    if IS_READ.get() {
        LAST_TOLD.with(|last| last.set(here(was_named)));
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&IS_READ, false);
}

pub(crate) fn forget() {
    IS_READ.set(false);
    NAMED.set(None);
}

#[cfg(test)]
mod tests {
    use crate::{Headless, column, text, time_zone};

    #[test]
    fn what_shows_the_time_zone_follows_the_phone() {
        let open = || Headless::new(400.0, 100.0, 1.0, || column().child(text(time_zone)));
        let mut app = open();
        assert_eq!(app.read(), ["UTC"]);
        for (zone, hours) in [
            ("America/Sao_Paulo", -3.0),
            ("Asia/Kolkata", 5.5),
            ("Asia/Colombo", 5.5),
        ] {
            app.set_time_zone(zone, hours);
            assert_eq!(app.read(), [zone]);
            assert_eq!(time_zone(), zone);
        }
        assert_eq!(open().read(), ["UTC"], "on another phone");
    }
}

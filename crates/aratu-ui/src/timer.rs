//! Things to do later, on the thread of the UI.

#![cfg_attr(
    target_os = "android",
    allow(
        clippy::missing_const_for_thread_local,
        reason = "the macro expands to it where thread locals are not native"
    )
)]

use std::cell::RefCell;
use std::time::{Duration, Instant};

use aratu_reactive::on_cleanup;

use crate::clock;

struct Waiting {
    id: u64,
    at: Instant,
    run: Box<dyn FnOnce()>,
}

/// The number of the last one asked for, and the ones not done yet, the earliest first.
type Timers = (u64, Vec<Waiting>);

thread_local! {
    static WAITING: RefCell<Timers> = const { RefCell::new((0, Vec::new())) };
}

/// Something `after` will do; dropping it changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer(u64);

impl Timer {
    /// Forgets it; `false` when it was done already.
    pub fn cancel(self) -> bool {
        WAITING.with_borrow_mut(|(_, waiting)| {
            let before = waiting.len();
            waiting.retain(|timer| timer.id != self.0);
            waiting.len() != before
        })
    }

    pub(crate) fn is_waiting(self) -> bool {
        WAITING.with_borrow(|(_, waiting)| waiting.iter().any(|timer| timer.id == self.0))
    }
}

/// Calls `run` once `delay` has passed, unless the scope it was asked in ends first.
pub fn after(delay: Duration, run: impl FnOnce() + 'static) -> Timer {
    let timer = at(clock::now() + delay, run);
    on_cleanup(move || {
        timer.cancel();
    });
    timer
}

/// Calls `run` once a time has come, whatever scope it is asked in.
pub(crate) fn at(at: Instant, run: impl FnOnce() + 'static) -> Timer {
    let run = Box::new(run);
    WAITING.with_borrow_mut(|(last, waiting)| {
        *last += 1;
        let place = waiting.partition_point(|timer| timer.at <= at);
        waiting.insert(place, Waiting { id: *last, at, run });
        Timer(*last)
    })
}

/// When the next one is due.
pub(crate) fn next() -> Option<Instant> {
    WAITING.with_borrow(|(_, waiting)| waiting.first().map(|timer| timer.at))
}

/// Runs the ones due, the earliest first.
pub(crate) fn run_due(now: Instant) {
    let due: Vec<Waiting> = WAITING.with_borrow_mut(|(_, waiting)| {
        let due = waiting.partition_point(|timer| timer.at <= now);
        waiting.drain(..due).collect()
    });
    for timer in due {
        (timer.run)();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use aratu_reactive::scope;

    use super::*;

    #[test]
    fn timers_run_in_order_once_they_are_due() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let note = |what: &'static str| {
            let seen = Rc::clone(&seen);
            move || seen.borrow_mut().push(what)
        };
        let start = Instant::now();
        after(Duration::from_secs(20), note("second"));
        after(Duration::from_secs(10), note("first"));
        after(Duration::from_secs(60), note("later"));
        let gone = after(Duration::from_secs(5), note("cancelled"));
        assert!(gone.cancel());
        assert!(!gone.cancel());

        run_due(start + Duration::from_secs(1));
        assert!(seen.borrow().is_empty());
        run_due(start + Duration::from_secs(30));
        assert_eq!(*seen.borrow(), ["first", "second"]);
        assert!(next().is_some_and(|at| at > start + Duration::from_secs(59)));
    }

    #[test]
    fn a_timer_can_ask_for_the_next_one() {
        let count = Rc::new(RefCell::new(0));
        fn tick(count: Rc<RefCell<u32>>) {
            after(Duration::ZERO, move || {
                *count.borrow_mut() += 1;
                tick(count);
            });
        }
        tick(Rc::clone(&count));
        run_due(Instant::now());
        run_due(Instant::now());
        assert_eq!(*count.borrow(), 2);
    }

    #[test]
    fn a_timer_ends_with_the_scope_it_was_asked_in() {
        let ran = Rc::new(RefCell::new(false));
        let sink = Rc::clone(&ran);
        let (screen, _) = scope(|| after(Duration::ZERO, move || *sink.borrow_mut() = true));
        screen.dispose();
        run_due(Instant::now());
        assert!(!*ran.borrow());
        assert_eq!(next(), None);
    }
}

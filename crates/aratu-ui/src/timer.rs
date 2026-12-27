//! Timers on the UI thread.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use aratu_reactive::{Ignorable, MayBeIgnored, on_cleanup};

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::clock;
use crate::host::rest;

struct ScheduledCall {
    id: u64,
    at: Instant,
    comes_at_end: bool,
    run: Box<dyn FnOnce()>,
}

type Timers = (u64, Vec<ScheduledCall>);

thread_local! {
    static WAITING: RefCell<Timers> = const { RefCell::new((0, Vec::new())) };
}

/// A handle to a scheduled call. Dropping it does not cancel the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer(u64);

impl MayBeIgnored for Timer {}

impl Timer {
    /// Cancels the call. Returns `false` when it had already run.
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

/// Calls `run` after a delay, unless its scope ends first.
pub fn after<R: Ignorable>(delay: Duration, run: impl FnOnce() -> R + 'static) -> Timer {
    let run = move || {
        run();
    };
    let timer = at(clock::now() + delay, run);
    on_cleanup(move || {
        timer.cancel();
    });
    timer
}

/// Calls `run` after a delay, or as the app ends if that comes first, once its last scope is gone. It is for
/// what a crate gives back to the system, and not for what a screen does.
pub fn after_or_at_end(delay: Duration, run: impl FnOnce() + 'static) -> Timer {
    schedule(clock::now() + delay, true, run)
}

pub(crate) fn at(at: Instant, run: impl FnOnce() + 'static) -> Timer {
    schedule(at, false, run)
}

fn schedule(at: Instant, comes_at_end: bool, run: impl FnOnce() + 'static) -> Timer {
    let run = Box::new(run);
    let timer = WAITING.with_borrow_mut(|(last, waiting)| {
        *last += 1;
        let place = waiting.partition_point(|timer| timer.at <= at);
        let call = ScheduledCall {
            id: *last,
            at,
            comes_at_end,
            run,
        };
        waiting.insert(place, call);
        Timer(*last)
    });
    rest::note_change();
    timer
}

pub(crate) fn run_at_end() {
    let left = WAITING.with_borrow_mut(|(_, waiting)| std::mem::take(waiting));
    for timer in left {
        if timer.comes_at_end {
            (timer.run)();
        }
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept, first_id: u64) {
    kept.ref_cell(&WAITING, (first_id, Vec::new()));
}

pub(crate) fn reset() {
    let gone = WAITING.with_borrow_mut(|(_, waiting)| std::mem::take(waiting));
    drop(gone);
}

pub(crate) fn next() -> Option<Instant> {
    WAITING.with_borrow(|(_, waiting)| waiting.first().map(|timer| timer.at))
}

pub(crate) fn run_due(now: Instant) {
    let due: Vec<ScheduledCall> = WAITING.with_borrow_mut(|(_, waiting)| {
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
        after(Duration::from_mins(1), note("later"));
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

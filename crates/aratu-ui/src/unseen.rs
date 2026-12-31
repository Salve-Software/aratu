//! The work of an app that nobody sees: the system has started its process for it, and there is no screen.

use std::cell::Cell;
use std::future::Future;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use aratu_shell::Waker;

use crate::{clock, root, screen, spawn, task, timer};

thread_local! {
    static IS_UNSEEN: Cell<bool> = const { Cell::new(false) };
    static IS_WOKEN: Cell<bool> = const { Cell::new(false) };
    static IS_OPEN: Cell<bool> = const { Cell::new(false) };
}

/// Returns whether this thread runs an app for its work alone, where `run` opens nothing.
#[doc(hidden)]
pub fn is_unseen() -> bool {
    IS_UNSEEN.get()
}

/// Does what `run` does before it opens the app, and then what `work` returns, on a thread that has no app.
/// Returns whether it was done within this time.
#[doc(hidden)]
pub fn run_unseen<F: Future<Output = ()> + 'static>(
    run: impl FnOnce(),
    work: impl FnOnce() -> Option<F>,
    longest: Duration,
) -> bool {
    as_unseen(|| {
        root::stop_before_opening(run);
        let is_done = work().is_none_or(|work| wait_for(work, Instant::now() + longest));
        screen::forget_app();
        is_done
    })
}

pub(crate) fn as_unseen<R>(f: impl FnOnce() -> R) -> R {
    IS_UNSEEN.set(true);
    let returned = f();
    IS_UNSEEN.set(false);
    IS_WOKEN.set(false);
    returned
}

fn wait_for(work: impl Future<Output = ()> + 'static, end: Instant) -> bool {
    let this_thread = thread::current();
    wake_unseen_by(move || this_thread.unpark());
    let is_done = Rc::new(Cell::new(false));
    let done = Rc::clone(&is_done);
    spawn(async move {
        work.await;
        done.set(true);
    });
    loop {
        let next = turn_of_unseen().map_or(end, |at| at.min(end));
        let now = Instant::now();
        if is_done.get() || now >= end {
            return is_done.get();
        }
        thread::park_timeout(next.saturating_duration_since(now));
    }
}

/// Does this in `run`, before the app opens, which waits for it at most this long. Then it goes on beside the app.
#[doc(hidden)]
pub fn do_before_opening(work: impl Future<Output = ()> + 'static, longest: Duration) {
    wait_for(work, Instant::now() + longest);
}

/// Returns whether an app is open on this thread, which then goes on with its futures by itself.
#[doc(hidden)]
pub fn is_open() -> bool {
    IS_OPEN.get()
}

pub(crate) fn set_open(is_open: bool) {
    IS_OPEN.set(is_open);
    IS_WOKEN.set(false);
}

/// Returns whether the app was woken to work and has no screen, so that the system may end it as soon as the work is
/// done. What is to stay is written at once then.
#[doc(hidden)]
pub fn works_unseen() -> bool {
    is_unseen() || IS_WOKEN.get()
}

/// Calls `wake`, from any thread, when a future can go on, until an app opens on this one. `turn_of_unseen` has
/// to follow.
#[doc(hidden)]
pub fn wake_unseen_by(wake: impl Fn() + Send + Sync + 'static) {
    IS_WOKEN.set(true);
    task::set_waker(Waker::new(wake));
}

/// Goes on with the futures and the timers that are due. Returns when the next timer is.
#[doc(hidden)]
pub fn turn_of_unseen() -> Option<Instant> {
    timer::run_due(clock::now());
    while task::is_any_ready() {
        task::run_ready();
    }
    timer::next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, background, now, run, sleep, text};

    fn app() {
        assert!(is_unseen());
        run(Config::default(), || {
            panic!("an app that nobody sees mounts nothing");
            #[expect(unreachable_code, reason = "the type of the closure")]
            text("App")
        })
        .expect("nothing opens");
    }

    #[test]
    fn work_goes_on_to_its_end_without_a_screen() {
        let told = Rc::new(Cell::new(0));
        let tell = Rc::clone(&told);
        let work = || {
            Some(async move {
                sleep(Duration::from_millis(5)).await;
                tell.set(background(|| 7).await);
            })
        };
        assert!(run_unseen(app, work, Duration::from_secs(30)));
        assert_eq!(told.get(), 7);
        assert!(!is_unseen());
    }

    #[test]
    fn work_that_takes_too_long_is_given_up() {
        let began = now();
        let work = || Some(sleep(Duration::from_hours(1)));
        assert!(!run_unseen(app, work, Duration::from_millis(20)));
        assert!(began.elapsed() < Duration::from_secs(20));
        assert_eq!(timer::next(), None, "nothing of it is left");
    }

    #[test]
    fn an_app_without_such_work_is_done() {
        let nothing = || None::<std::future::Ready<()>>;
        assert!(run_unseen(app, nothing, Duration::ZERO));
    }
}

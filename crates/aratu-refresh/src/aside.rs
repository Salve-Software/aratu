//! Asks the system to wake the app, on another thread: it takes a millisecond, which the first frame needs.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

static WANTED: Mutex<Option<Duration>> = Mutex::new(None);
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// Whichever thread is last asks for what was wanted last.
pub(crate) fn want(interval: Option<Duration>, ask: fn(Option<Duration>)) {
    *lock(&WANTED) = interval;
    let thread = thread::Builder::new().name("aratu-refresh".into());
    let _ = thread.spawn(move || {
        let _turn = lock(&ONE_AT_A_TIME);
        let wanted = *lock(&WANTED);
        ask(wanted);
    });
}

//! Hears that the clock or the time zone of the phone was set while an app is open, as after a flight.

use std::cell::Cell;
use std::sync::{Mutex, Once, PoisonError};

use aratu_reactive::unowned;

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::{Sender, background, clock, listen_outside, place, today};

static LISTENERS: Mutex<Vec<Sender<()>>> = Mutex::new(Vec::new());

thread_local! {
    static ARE_FOLLOWED: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn follow() {
    static WATCH: Once = Once::new();
    if clock::is_of_test() || ARE_FOLLOWED.replace(true) {
        return;
    }
    let Some(listener) = unowned(|| listen_outside("clocks", |()| look_again())) else {
        return;
    };
    let mut listeners = LISTENERS.lock().unwrap_or_else(PoisonError::into_inner);
    listeners.push(listener);
    drop(listeners);
    WATCH.call_once(|| background::begin(|| aratu_shell::watch_clocks(tell)));
}

pub(crate) fn look_again() {
    today::look_at_the_clock();
    place::tell_if_it_is_another();
}

fn tell() {
    let mut listeners = LISTENERS.lock().unwrap_or_else(PoisonError::into_inner);
    listeners.retain(Sender::is_heard);
    for listener in &*listeners {
        listener.send(());
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&ARE_FOLLOWED, false);
}

pub(crate) fn forget() {
    ARE_FOLLOWED.set(false);
}

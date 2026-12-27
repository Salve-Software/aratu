//! Whether there is a network, as the system tells it.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, Once, PoisonError};

use aratu_reactive::{Signal, reading, signal, unowned};

use super::{server, websocket};
use crate::{Headless, Sender, listen};

struct Network {
    is_there: bool,
    listeners: Vec<Sender<bool>>,
}

static NETWORK: Mutex<Network> = Mutex::new(Network {
    is_there: true,
    listeners: Vec::new(),
});

thread_local! {
    static IS_ONLINE: Signal<bool> = unowned(|| signal(true));
    static IS_FOLLOWED: Cell<bool> = const { Cell::new(false) };
}

/// Returns whether there is a network. Reactive. The system is wrong at times, so this is for what a
/// screen says, and not to refuse a request.
#[cfg_attr(debug_assertions, track_caller)]
pub fn is_online() -> bool {
    follow();
    reading(|| IS_ONLINE.with(|is_online| is_online.get()))
}

fn lock() -> MutexGuard<'static, Network> {
    NETWORK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn follow() {
    static WATCH: Once = Once::new();
    if Headless::is_running() || IS_FOLLOWED.replace(true) {
        return;
    }
    let listener = unowned(|| listen(set_online));
    let mut network = lock();
    if !network.is_there {
        listener.send(false);
    }
    network.listeners.push(listener);
    drop(network);
    WATCH.call_once(|| aratu_shell::watch_network(tell));
}

fn tell(is_there: bool) {
    let mut network = lock();
    network.is_there = is_there;
    network.listeners.retain(Sender::is_heard);
    for listener in &network.listeners {
        listener.send(is_there);
    }
}

pub(super) fn is_lost() -> bool {
    Headless::is_running() && !IS_ONLINE.with(|is_online| is_online.get_untracked())
}

pub(crate) fn set_in_test(is_there: bool) {
    if !is_there {
        server::lose_connections();
        websocket::lose_connections();
    }
    set_online(is_there);
}

fn set_online(is_there: bool) {
    IS_ONLINE.with(|is_online| {
        if is_online.get_untracked() != is_there {
            is_online.set(is_there);
        }
    });
}

pub(crate) fn forget() {
    IS_FOLLOWED.set(false);
}

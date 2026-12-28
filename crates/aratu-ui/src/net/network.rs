//! Whether there is a network, as the system tells it.

use std::cell::{Cell, RefCell};
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::task::{Poll, Waker};
use std::time::Duration;

use aratu_reactive::{Signal, reading, signal, unowned};

use super::{server, websocket};
#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::host::pictures::loading::load_lost_images;
use crate::{Sender, clock, listen_outside, sleep};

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
    static WAITING: RefCell<Vec<Waker>> = const { RefCell::new(Vec::new()) };
}

/// Returns whether there is a network. Reactive. The system is wrong at times, so this is for what a
/// screen says: send a request all the same, or have it wait with `Fetch::wait_for_network`.
#[cfg_attr(debug_assertions, track_caller)]
pub fn is_online() -> bool {
    follow();
    reading(|| IS_ONLINE.with(|is_online| is_online.get()))
}

fn lock() -> MutexGuard<'static, Network> {
    NETWORK.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn follow() {
    static WATCH: Once = Once::new();
    if clock::is_of_test() || IS_FOLLOWED.replace(true) {
        return;
    }
    let Some(listener) = unowned(|| listen_outside("network", set_online)) else {
        return;
    };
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
    clock::is_of_test() && !IS_ONLINE.with(|is_online| is_online.get_untracked())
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
    WAITING.take().into_iter().for_each(Waker::wake);
    if is_there {
        load_lost_images();
    }
}

pub(super) async fn becomes(is_there: bool, within: Duration) -> bool {
    let mut is_over = pin!(sleep(within));
    let look = poll_fn(|cx| {
        if IS_ONLINE.with(|is_online| is_online.get_untracked()) == is_there {
            return Poll::Ready(true);
        }
        WAITING.with_borrow_mut(|waiting| {
            if !waiting.iter().any(|waker| waker.will_wake(cx.waker())) {
                waiting.push(cx.waker().clone());
            }
        });
        is_over.as_mut().poll(cx).map(|()| false)
    });
    look.await
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&IS_FOLLOWED, false);
    kept.ref_cell(&WAITING, Vec::new());
}

pub(crate) fn forget() {
    IS_FOLLOWED.set(false);
}

//! What the system does for an app only while something on its screen asks for it.

use std::cell::Cell;
use std::rc::Rc;
use std::thread::LocalKey;

use aratu_reactive::{effect, on_cleanup, owner};

use crate::launch_number;

/// A state of the phone that lasts while anything in the app asks for it, for the crate that has it to
/// keep in a thread local.
#[doc(hidden)]
#[derive(Debug)]
pub struct Held {
    askers: Cell<usize>,
    launch: Cell<u32>,
    set: fn(bool),
}

impl Held {
    pub const fn new(set: fn(bool)) -> Self {
        Self {
            askers: Cell::new(0),
            launch: Cell::new(0),
            set,
        }
    }

    // An app that a test ends calls nothing, so its askers are still counted.
    fn askers(&self) -> usize {
        if self.launch.replace(launch_number()) != launch_number() {
            self.askers.set(0);
        }
        self.askers.get()
    }

    #[cfg(feature = "hosted")]
    pub(crate) fn swap(&self, other: &Self) {
        self.askers.swap(&other.askers);
        self.launch.swap(&other.launch);
    }

    pub fn is_on(&self) -> bool {
        self.askers() > 0
    }

    fn count(&self, asks: bool) {
        let before = self.askers();
        let now = if asks {
            before + 1
        } else {
            before.saturating_sub(1)
        };
        self.askers.set(now);
        if (before > 0) != (now > 0) {
            (self.set)(now > 0);
        }
    }
}

/// Keeps a state on while `when` is true, until what is being described ends. `name` is the function of
/// the app that asked.
#[doc(hidden)]
#[track_caller]
pub fn hold_while(state: &'static LocalKey<Held>, name: &str, when: Box<dyn Fn() -> bool>) {
    debug_assert!(
        owner().is_some(),
        "`{name}` was called in a handler, such as that of a tap, where nothing would end it. Call it \
         while the screen is described, with a signal that the handler sets: `{name}(is_playing)`"
    );
    if owner().is_none() {
        return;
    }
    let asks = Rc::new(Cell::new(false));
    let is_asking = Rc::clone(&asks);
    let ask = move |now| {
        if asks.replace(now) != now {
            state.with(|state| state.count(now));
        }
    };
    effect(move || ask(when()));
    on_cleanup(move || {
        if is_asking.replace(false) {
            state.with(|state| state.count(false));
        }
    });
}

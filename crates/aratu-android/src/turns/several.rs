//! Several apps on one thread. One of them is the current one, until another has something to do.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use jni::Env;

use super::{Guest, Seat};
use crate::inbox::Inbox;

thread_local! {
    static CURRENT: RefCell<Option<Rc<Seat>>> = const { RefCell::new(None) };
    static IS_OPENING: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn open_app(open: impl FnOnce()) {
    let has_room = put_current_aside();
    assert!(
        has_room,
        "an app opens in the middle of a turn of another one"
    );
    IS_OPENING.set(true);
    open();
    IS_OPENING.set(false);
}

// Returns `false` if an app is at work, in the middle of which no other can come.
fn put_current_aside() -> bool {
    let Some(seat) = CURRENT.with_borrow(Clone::clone) else {
        return !IS_OPENING.get();
    };
    let Some(mut guest) = seat.guest_between_turns.take() else {
        return false;
    };
    guest.set_current(false);
    seat.guest_between_turns.set(Some(guest));
    CURRENT.take();
    true
}

pub(crate) fn has_own_thread(_inbox: &Inbox) -> bool {
    false
}

pub(super) fn take(seat: &Rc<Seat>) {
    IS_OPENING.set(false);
    CURRENT.set(Some(Rc::clone(seat)));
}

pub(super) fn begin_turn(seat: &Rc<Seat>) -> Option<Box<dyn Guest>> {
    let is_current = |current: &Option<Rc<Seat>>| {
        current
            .as_ref()
            .is_some_and(|current| Rc::ptr_eq(current, seat))
    };
    if CURRENT.with_borrow(is_current) {
        return seat.guest_between_turns.take();
    }
    if !put_current_aside() {
        return None;
    }
    let mut guest = seat.guest_between_turns.take()?;
    seat.inbox.make_own();
    CURRENT.set(Some(Rc::clone(seat)));
    guest.set_current(true);
    Some(guest)
}

pub(super) fn app_ended(env: &mut Env, seat: &Seat) -> jni::errors::Result<()> {
    CURRENT.take();
    seat.inbox.app_ended(env)
}

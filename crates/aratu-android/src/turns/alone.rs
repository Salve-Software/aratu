//! An app that is alone on its thread. On the main thread it takes the place of the one before.

use std::rc::Rc;

use jni::{Env, jni_sig, jni_str};

use super::{Guest, SEATS, Seat};
use crate::events::{ActivityEvent, Event};
use crate::inbox::Inbox;

pub(crate) fn open_app(open: impl FnOnce()) {
    replace_app();
    open();
}

// An activity comes while the last one goes.
fn replace_app() {
    let Some(seat) = SEATS.with_borrow_mut(Vec::pop) else {
        return;
    };
    if let Some(mut guest) = seat.guest_between_turns.take() {
        seat.inbox.await_state();
        for event in [ActivityEvent::Stopped, ActivityEvent::StateNeeded] {
            seat.inbox.add(Event::Activity(event));
        }
        guest.take_turn();
        guest.end();
    }
    seat.inbox.app_was_replaced();
}

pub(crate) fn has_own_thread(inbox: &Inbox) -> bool {
    !inbox.is_on_main_thread
}

pub(super) fn take(_seat: &Rc<Seat>) {}

pub(super) fn begin_turn(seat: &Rc<Seat>) -> Option<Box<dyn Guest>> {
    seat.guest_between_turns.take()
}

pub(super) fn app_ended(env: &mut Env, seat: &Seat) -> jni::errors::Result<()> {
    if has_own_thread(&seat.inbox) {
        quit_looper(env)
    } else {
        seat.inbox.app_ended(env)
    }
}

fn quit_looper(env: &mut Env) -> jni::errors::Result<()> {
    let class = jni_str!("android/os/Looper");
    let own = jni_sig!("()Landroid/os/Looper;");
    let looper = env.call_static_method(class, jni_str!("myLooper"), own, &[])?;
    env.call_method(looper.l()?, jni_str!("quit"), jni_sig!("()V"), &[])?;
    Ok(())
}

//! What waits until the app has shown something, so as not to delay it.

use std::cell::{Cell, RefCell};
use std::future::poll_fn;
use std::task::{Poll, Waker};

// Each frame begins once the one before it was drawn.
const FRAMES_UNTIL_ONE_IS_DRAWN: u8 = 2;

thread_local! {
    static FRAMES: Cell<u8> = const { Cell::new(0) };
    static WAITING: RefCell<Vec<Waker>> = const { RefCell::new(Vec::new()) };
}

/// Waits until the first frame of the app was drawn.
#[doc(hidden)]
pub async fn first_frame() {
    poll_fn(|cx| {
        if is_drawn() {
            return Poll::Ready(());
        }
        WAITING.with_borrow_mut(|waiting| waiting.push(cx.waker().clone()));
        Poll::Pending
    })
    .await;
}

fn is_drawn() -> bool {
    FRAMES.get() == FRAMES_UNTIL_ONE_IS_DRAWN
}

pub(crate) fn begin_frame() {
    if is_drawn() {
        return;
    }
    FRAMES.set(FRAMES.get() + 1);
    if is_drawn() {
        WAITING.take().into_iter().for_each(Waker::wake);
    }
}

pub(crate) fn is_awaited() -> bool {
    !is_drawn() && WAITING.with_borrow(|waiting| !waiting.is_empty())
}

pub(crate) fn reset() {
    FRAMES.set(0);
    drop(WAITING.take());
}

#[cfg(test)]
mod tests {
    use crate::{Headless, first_frame, signal, spawn, text};

    #[test]
    fn what_waits_for_the_first_frame_comes_after_it_and_at_once_later() {
        let order = signal(Vec::new());
        let note = move |what: &'static str| order.update(|all| all.push(what));
        let mut app = Headless::launch(move || {
            crate::run(crate::Config::default(), move || {
                spawn(async move {
                    first_frame().await;
                    note("late");
                });
                note("described");
                text("Hello").on_tap(move || {
                    spawn(async move {
                        first_frame().await;
                        note("tapped");
                    })
                })
            })
        });
        assert_eq!(order.get_untracked(), ["described"]);
        app.settle();
        assert_eq!(order.get_untracked(), ["described", "late"]);
        app.tap("Hello");
        assert_eq!(order.get_untracked(), ["described", "late", "tapped"]);
    }
}

//! What the system tells, on any of its threads, until the app takes it.

use std::cell::RefCell;
use std::future::poll_fn;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use aratu_ui::{Scope, Sender, listen_outside, scope, sleep, unowned};

use crate::{Error, Position};

pub(crate) type Told = Result<Position, Error>;

#[derive(Default)]
struct Last {
    told: Option<Told>,
    waker: Option<Waker>,
}

pub(crate) struct News {
    last: Rc<RefCell<Last>>,
    listening: Scope,
}

impl Drop for News {
    fn drop(&mut self) {
        self.listening.dispose();
    }
}

impl News {
    pub(crate) fn new() -> (Self, Option<Sender<Told>>) {
        let last = Rc::<RefCell<Last>>::default();
        let heard = Rc::clone(&last);
        let hear = move |told| {
            let mut last = heard.borrow_mut();
            last.told = Some(told);
            let waker = last.waker.take();
            drop(last);
            if let Some(waker) = waker {
                waker.wake();
            }
        };
        let (listening, teller) = unowned(|| scope(|| listen_outside("positions", hear)));
        (Self { last, listening }, teller)
    }

    fn poll(&self, cx: &Context<'_>) -> Poll<Told> {
        let mut last = self.last.borrow_mut();
        if let Some(told) = last.told.take() {
            return Poll::Ready(told);
        }
        last.waker = Some(cx.waker().clone());
        Poll::Pending
    }

    pub(crate) async fn next(&self) -> Told {
        poll_fn(|cx| self.poll(cx)).await
    }

    pub(crate) async fn next_within(&self, longest: Duration) -> Option<Told> {
        let mut is_over = pin!(sleep(longest));
        let look = poll_fn(|cx| match self.poll(cx) {
            Poll::Ready(told) => Poll::Ready(Some(told)),
            Poll::Pending => is_over.as_mut().poll(cx).map(|()| None),
        });
        look.await
    }
}

//! What the system tells, on any of its threads, until the app takes it.

use std::future::poll_fn;
use std::pin::pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use aratu_ui::sleep;

use crate::{Error, Position};

type Told = Result<Position, Error>;

#[derive(Default)]
struct Last {
    told: Option<Told>,
    waker: Option<Waker>,
}

#[derive(Default)]
pub(crate) struct News(Mutex<Last>);

impl News {
    fn lock(&self) -> MutexGuard<'_, Last> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn tell(&self, told: Told) {
        let mut last = self.lock();
        last.told = Some(told);
        let waker = last.waker.take();
        drop(last);
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    fn poll(&self, cx: &Context<'_>) -> Poll<Told> {
        let mut last = self.lock();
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

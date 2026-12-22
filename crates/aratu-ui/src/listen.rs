//! Channels from any thread to the UI thread.

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use crate::spawn;

struct Told<T> {
    news: Vec<T>,
    waker: Option<Waker>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sends values to the function given to `listen`, from any thread.
pub struct Teller<T>(Arc<Mutex<Told<T>>>);

impl<T> Clone for Teller<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> std::fmt::Debug for Teller<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Teller")
    }
}

impl<T> Teller<T> {
    pub fn tell(&self, news: T) {
        let mut told = lock(&self.0);
        told.news.push(news);
        let waker = told.waker.take();
        drop(told);
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// Calls `hear` on the UI thread with every value sent from any thread, in order, until its scope
/// ends.
pub fn listen<T: 'static>(mut hear: impl FnMut(T) + 'static) -> Teller<T> {
    let told = Arc::new(Mutex::new(Told {
        news: Vec::new(),
        waker: None,
    }));
    let teller = Teller(Arc::clone(&told));
    spawn(poll_fn(move |cx| {
        let mut told = lock(&told);
        told.waker = Some(cx.waker().clone());
        let news = std::mem::take(&mut told.news);
        drop(told);
        news.into_iter().for_each(&mut hear);
        Poll::Pending
    }));
    teller
}

struct Place<T> {
    given: Option<T>,
    waker: Option<Waker>,
    left: bool,
}

/// Completes a `Reply`, from any thread.
pub struct Replier<T>(Arc<Mutex<Place<T>>>);

impl<T> std::fmt::Debug for Replier<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Replier")
    }
}

impl<T> Replier<T> {
    pub fn give(self, value: T) {
        lock(&self.0).given = Some(value);
    }
}

impl<T> Drop for Replier<T> {
    fn drop(&mut self) {
        let mut place = lock(&self.0);
        place.left = true;
        let waker = place.waker.take();
        drop(place);
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// A future completed by its `Replier`. It resolves to `None` if the `Replier` is dropped first.
#[must_use = "it waits for nothing until it is awaited"]
pub struct Reply<T>(Arc<Mutex<Place<T>>>);

impl<T> Future for Reply<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
        let mut place = lock(&self.0);
        let given = place.given.take();
        if given.is_some() || place.left {
            return Poll::Ready(given);
        }
        place.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

/// Creates a future and the handle that completes it.
pub fn reply<T>() -> (Replier<T>, Reply<T>) {
    let place = Arc::new(Mutex::new(Place {
        given: None,
        waker: None,
        left: false,
    }));
    (Replier(Arc::clone(&place)), Reply(place))
}

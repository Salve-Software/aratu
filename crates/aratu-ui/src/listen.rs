//! What any thread tells, heard on the thread of the UI.

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use crate::spawn;

/// What was told and not heard yet, and who waits for more.
struct Told<T> {
    news: Vec<T>,
    waker: Option<Waker>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Tells things, from any thread, to what `listen` was given.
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

/// Calls `hear` on this thread, where signals are, with each thing told from any thread, in order.
/// It is dropped when the scope or the effect it was asked in ends or runs again.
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

/// What is given once, who waits for it, and whether nobody will give it any more.
struct Place<T> {
    given: Option<T>,
    waker: Option<Waker>,
    left: bool,
}

/// Gives a `Reply`, from any thread, what it waits for.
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

/// Waits for what its `Replier` gives: nothing, when that is dropped before.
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

/// A place for something that is awaited here and given on whatever thread it comes.
pub fn reply<T>() -> (Replier<T>, Reply<T>) {
    let place = Arc::new(Mutex::new(Place {
        given: None,
        waker: None,
        left: false,
    }));
    (Replier(Arc::clone(&place)), Reply(place))
}

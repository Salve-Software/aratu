//! What any thread tells, heard on the thread of the UI.

use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};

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

//! Channels from any thread to the UI thread.

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll, Waker};

use crate::{Ignorable, spawn};

struct Queue<T> {
    values: Vec<T>,
    waker: Option<Waker>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sends values to the function given to `listen`, from any thread. Once that has ended with its scope,
/// what is sent is dropped.
pub struct Sender<T>(Weak<Mutex<Queue<T>>>);

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self(Weak::clone(&self.0))
    }
}

impl<T> std::fmt::Debug for Sender<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sender")
    }
}

impl<T> Sender<T> {
    pub fn send(&self, value: T) {
        let Some(queue) = self.0.upgrade() else {
            return;
        };
        let mut queue = lock(&queue);
        queue.values.push(value);
        let waker = queue.waker.take();
        drop(queue);
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Returns whether the function given to `listen` is still there.
    pub fn is_heard(&self) -> bool {
        self.0.strong_count() > 0
    }
}

/// Calls `handler` on the UI thread with every value sent from any thread, in order, until its scope
/// ends.
pub fn listen<T: 'static, R: Ignorable>(mut handler: impl FnMut(T) -> R + 'static) -> Sender<T> {
    let queue = Arc::new(Mutex::new(Queue {
        values: Vec::new(),
        waker: None,
    }));
    let sender = Sender(Arc::downgrade(&queue));
    spawn(poll_fn(move |cx| {
        let mut queue = lock(&queue);
        queue.waker = Some(cx.waker().clone());
        let values = std::mem::take(&mut queue.values);
        drop(queue);
        for value in values {
            handler(value);
        }
        Poll::Pending
    }));
    sender
}

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
    is_closed: bool,
}

/// Completes a `Reply`, from any thread.
pub struct ReplySender<T>(Arc<Mutex<Slot<T>>>);

impl<T> std::fmt::Debug for ReplySender<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReplySender")
    }
}

impl<T> ReplySender<T> {
    pub fn send(self, value: T) {
        lock(&self.0).value = Some(value);
    }

    /// Returns whether the `Reply` still exists.
    pub fn is_awaited(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }
}

impl<T> Drop for ReplySender<T> {
    fn drop(&mut self) {
        let mut slot = lock(&self.0);
        slot.is_closed = true;
        let waker = slot.waker.take();
        drop(slot);
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// A future completed by its `ReplySender`. It resolves to `None` if the `ReplySender` is dropped first.
#[must_use = "it waits for nothing until it is awaited"]
pub struct Reply<T>(Arc<Mutex<Slot<T>>>);

impl<T> std::fmt::Debug for Reply<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reply")
    }
}

impl<T> Future for Reply<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
        let mut slot = lock(&self.0);
        let value = slot.value.take();
        if value.is_some() || slot.is_closed {
            return Poll::Ready(value);
        }
        slot.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

/// Creates a future and the handle that completes it.
pub fn reply<T>() -> (ReplySender<T>, Reply<T>) {
    let slot = Arc::new(Mutex::new(Slot {
        value: None,
        waker: None,
        is_closed: false,
    }));
    (ReplySender(Arc::clone(&slot)), Reply(slot))
}

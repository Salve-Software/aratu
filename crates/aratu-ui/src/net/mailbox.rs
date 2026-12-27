use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

struct Content<T> {
    value: T,
    wakers: Vec<Waker>,
}

pub(super) struct Mailbox<T>(Arc<Mutex<Content<T>>>);

impl<T> Clone for Mailbox<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Mailbox<T> {
    pub(super) fn new(value: T) -> Self {
        let wakers = Vec::new();
        Self(Arc::new(Mutex::new(Content { value, wakers })))
    }

    fn lock(&self) -> MutexGuard<'_, Content<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn read<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&self.lock().value)
    }

    pub(super) fn update(&self, change: impl FnOnce(&mut T)) {
        let mut content = self.lock();
        change(&mut content.value);
        let wakers = std::mem::take(&mut content.wakers);
        drop(content);
        wakers.into_iter().for_each(Waker::wake);
    }

    pub(super) async fn wait_for<R>(&self, mut find: impl FnMut(&mut T) -> Option<R>) -> R {
        poll_fn(|cx| self.poll_for(cx, &mut find)).await
    }

    pub(super) fn poll_for<R>(
        &self,
        cx: &mut Context<'_>,
        find: impl FnOnce(&mut T) -> Option<R>,
    ) -> Poll<R> {
        let mut content = self.lock();
        if let Some(found) = find(&mut content.value) {
            return Poll::Ready(found);
        }
        if !content
            .wakers
            .iter()
            .any(|waker| waker.will_wake(cx.waker()))
        {
            content.wakers.push(cx.waker().clone());
        }
        Poll::Pending
    }
}

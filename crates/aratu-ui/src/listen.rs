//! Channels from any thread to the UI thread.

use std::any::{type_name, type_name_of_val};
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll, Waker};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::tape;
use crate::tape::gate::{Pass, Ticket};
use crate::{Ignorable, spawn};

type Write<T> = fn(&T) -> Vec<u8>;

/// How a value from outside is written on the tape of an app, and read again. `None` cannot be read.
#[doc(hidden)]
pub struct Written<T> {
    pub write: Write<T>,
    pub read: fn(&[u8]) -> Option<T>,
}

impl<T: Serialize + DeserializeOwned> Written<T> {
    const AS_JSON: Self = Self {
        write: |value| serde_json::to_vec(value).unwrap_or_default(),
        read: |json| serde_json::from_slice(json).ok(),
    };
}

// How what is sent gets to an app with a tape: written if it is not made again as the app is played.
struct Way<T> {
    pass: Pass,
    write: Option<Write<T>>,
}

impl<T> Way<T> {
    fn of_the_app(pass: Pass) -> Self {
        Self { pass, write: None }
    }

    fn from_outside(pass: Pass, write: Write<T>) -> Self {
        Self {
            pass,
            write: Some(write),
        }
    }
}

impl<T> Copy for Way<T> {}

impl<T> Clone for Way<T> {
    fn clone(&self) -> Self {
        *self
    }
}

struct Queue<T> {
    values: Vec<T>,
    waker: Option<Waker>,
    way: Option<Way<T>>,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            waker: None,
            way: None,
        }
    }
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
        let way = queue.way.filter(|_| tape::is_ever_on());
        if let Some(Way { pass, write }) = &way
            && let Some(write) = write
        {
            drop(queue);
            return pass.tell(write(&value));
        }
        queue.values.push(value);
        let waker = queue.waker.take();
        drop(queue);
        if let Some(waker) = waker {
            waker.wake();
        }
        if let Some(Way { pass, .. }) = way {
            pass.arrive();
        }
    }

    /// Returns whether the function given to `listen` is still there.
    pub fn is_heard(&self) -> bool {
        self.0.strong_count() > 0
    }
}

/// Calls `handler` on the UI thread with every value sent from any thread, in order, until its scope
/// ends.
pub fn listen<T: 'static, R: Ignorable>(handler: impl FnMut(T) -> R + 'static) -> Sender<T> {
    let queue = Arc::new(Mutex::new(Queue::default()));
    let (ticket, pass) = tape::door_for_own(|| type_name_of_val(&handler)).unzip();
    lock(&queue).way = pass.map(Way::of_the_app);
    hear(&queue, ticket, handler)
}

/// Does as `listen` for what the system sends, or another part of the phone, which an app that is played
/// again gets from its tape, by this name. Returns `None` then, as nothing has to be asked to send it.
#[doc(hidden)]
pub fn listen_outside<T, R: Ignorable>(
    name: &str,
    handler: impl FnMut(T) -> R + 'static,
) -> Option<Sender<T>>
where
    T: Serialize + DeserializeOwned + 'static,
{
    listen_outside_as(name, Written::AS_JSON, handler)
}

/// Does as `listen_outside`, for what is written in another way than as JSON.
#[doc(hidden)]
pub fn listen_outside_as<T: 'static, R: Ignorable>(
    name: &str,
    Written { write, read }: Written<T>,
    handler: impl FnMut(T) -> R + 'static,
) -> Option<Sender<T>> {
    if !tape::is_on() {
        return Some(listen(handler));
    }
    let queue = Arc::new(Mutex::new(Queue::default()));
    let taken = Arc::downgrade(&queue);
    let (ticket, pass) = tape::door_to_outside(name, move |told| {
        let queue = taken.upgrade().zip(read(told));
        queue
            .map(|(queue, value)| lock(&queue).values.push(value))
            .is_some()
    });
    lock(&queue).way = Some(Way::from_outside(pass, write));
    let sender = hear(&queue, Some(ticket), handler);
    (!tape::is_playing()).then_some(sender)
}

fn hear<T: 'static, R: Ignorable>(
    queue: &Arc<Mutex<Queue<T>>>,
    ticket: Option<Ticket>,
    mut handler: impl FnMut(T) -> R + 'static,
) -> Sender<T> {
    let sender = Sender(Arc::downgrade(queue));
    let queue = Arc::clone(queue);
    let mut heard = 0;
    spawn(poll_fn(move |cx| {
        let ticket = ticket.as_ref().filter(|_| tape::is_ever_on());
        let let_in = match ticket {
            Some(ticket) if ticket.lets_in(cx, heard + 1) => ticket.count() - heard,
            Some(_) => return Poll::Pending,
            None => usize::MAX,
        };
        let mut queue = lock(&queue);
        queue.waker = Some(cx.waker().clone()).filter(|_| ticket.is_none());
        let count = queue.values.len().min(let_in);
        let values: Vec<T> = queue.values.drain(..count).collect();
        heard += count;
        drop(queue);
        for value in values {
            handler(value);
        }
        if let Some(ticket) = ticket {
            ticket.lets_in(cx, heard + 1);
        }
        Poll::Pending
    }));
    sender
}

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
    is_closed: bool,
    way: Option<Way<T>>,
}

impl<T> Slot<T> {
    fn new(way: Option<Way<T>>) -> Self {
        Self {
            value: None,
            waker: None,
            is_closed: false,
            way,
        }
    }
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
        let way = slot.way.take().filter(|_| tape::is_ever_on());
        if let Some(Way { pass, write }) = &way
            && let Some(write) = write
        {
            let value = slot.value.take();
            drop(slot);
            return pass.tell(value.as_ref().map(write).unwrap_or_default());
        }
        slot.is_closed = true;
        let waker = slot.waker.take();
        drop(slot);
        if let Some(waker) = waker {
            waker.wake();
        }
        if let Some(Way { pass, .. }) = way {
            pass.arrive();
        }
    }
}

/// A future completed by its `ReplySender`. It resolves to `None` if the `ReplySender` is dropped first.
#[must_use = "it waits for nothing until it is awaited"]
pub struct Reply<T>(Arc<Mutex<Slot<T>>>, Option<Ticket>);

impl<T> std::fmt::Debug for Reply<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reply")
    }
}

impl<T> Future for Reply<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
        if self.1.as_ref().is_some_and(|ticket| !ticket.lets_in(cx, 1)) {
            return Poll::Pending;
        }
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
    let (ticket, pass) = tape::door_for_own(type_name::<T>).unzip();
    let slot = Arc::new(Mutex::new(Slot::new(pass.map(Way::of_the_app))));
    (ReplySender(Arc::clone(&slot)), Reply(slot, ticket))
}

/// Asks the system something, or another part of the phone, by a function that gets who to answer. An app
/// that is played again has the answer from its tape, by this name, and `ask` is not called.
#[doc(hidden)]
pub fn ask_outside<T>(name: &str, ask: impl FnOnce(ReplySender<T>)) -> Reply<T>
where
    T: Serialize + DeserializeOwned + 'static,
{
    ask_outside_as(name, Written::AS_JSON, ask)
}

/// Does as `ask_outside`, for an answer that is written in another way than as JSON.
#[doc(hidden)]
pub fn ask_outside_as<T: 'static>(
    name: &str,
    Written { write, read }: Written<T>,
    ask: impl FnOnce(ReplySender<T>),
) -> Reply<T> {
    if !tape::is_on() {
        let (sender, answer) = reply();
        ask(sender);
        return answer;
    }
    let slot = Arc::new(Mutex::new(Slot::new(None)));
    let taken = Arc::downgrade(&slot);
    let (ticket, pass) = tape::door_to_outside(name, move |told| {
        if let Some(slot) = taken.upgrade() {
            let mut slot = lock(&slot);
            slot.value = read(told);
            slot.is_closed = true;
        }
        true
    });
    if !tape::is_playing() {
        lock(&slot).way = Some(Way::from_outside(pass, write));
        ask(ReplySender(Arc::clone(&slot)));
    }
    Reply(slot, Some(ticket))
}

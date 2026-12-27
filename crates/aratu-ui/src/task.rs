//! Futures on the UI thread.

use std::cell::RefCell;
use std::future::Future;
use std::mem::ManuallyDrop;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Wake};
use std::time::{Duration, Instant};

use aratu_reactive::{MayBeIgnored, Scope, batch, on_cleanup, owner, unowned};
use aratu_shell::Waker;
use rustc_hash::FxHashMap;

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::clock;
use crate::timer::{self, Timer};

#[derive(Default)]
struct ReadyQueue {
    tasks: Mutex<Vec<u64>>,
    waker: Mutex<Option<Waker>>,
}

impl ReadyQueue {
    fn push(&self, task: u64) {
        let mut tasks = lock(&self.tasks);
        tasks.push(task);
        let first = tasks.len() == 1;
        drop(tasks);
        if first && let Some(waker) = &*lock(&self.waker) {
            waker.wake();
        }
    }
}

struct TaskWaker {
    task: u64,
    is_queued: AtomicBool,
    ready: Arc<ReadyQueue>,
}

impl Wake for TaskWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        if !self.is_queued.swap(true, Ordering::AcqRel) {
            self.ready.push(self.task);
        }
    }
}

struct RunningTask {
    future: Pin<Box<dyn Future<Output = ()>>>,
    waker: Arc<TaskWaker>,
    owner: Option<Scope>,
}

#[derive(Default)]
struct Tasks {
    last: u64,
    running: FxHashMap<u64, Option<RunningTask>>,
    ready: Arc<ReadyQueue>,
}

thread_local! {
    // Never dropped: at thread exit the futures may need thread locals that are already gone.
    static TASKS: RefCell<ManuallyDrop<Tasks>> = RefCell::default();
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A handle to a spawned future. Dropping it does not cancel the future.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Task(u64);

impl MayBeIgnored for Task {}

impl Task {
    /// Cancels the future. Returns `false` when it had already finished.
    pub fn cancel(self) -> bool {
        let running = TASKS.with_borrow_mut(|tasks| tasks.running.remove(&self.0));
        running.is_some()
    }
}

/// Runs a future on the UI thread. One that is spawned while an element is described, or in an
/// `effect`, ends with that. One that a tap or another handler spawns goes on until it is done.
pub fn spawn(future: impl Future<Output = ()> + 'static) -> Task {
    let owner = owner();
    let waker = TASKS.with_borrow_mut(|tasks| {
        tasks.last += 1;
        let waker = Arc::new(TaskWaker {
            task: tasks.last,
            is_queued: AtomicBool::new(false),
            ready: Arc::clone(&tasks.ready),
        });
        let running = RunningTask {
            future: Box::pin(future),
            waker: Arc::clone(&waker),
            owner,
        };
        tasks.running.insert(waker.task, Some(running));
        waker
    });
    let task = Task(waker.task);
    if owner.is_some() {
        on_cleanup(move || {
            task.cancel();
        });
    }
    waker.wake();
    task
}

pub(crate) fn set_waker(waker: Waker) {
    let ready = TASKS.with_borrow(|tasks| Arc::clone(&tasks.ready));
    *lock(&ready.waker) = Some(waker);
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept, first_id: u64) {
    let mut own = Tasks {
        last: first_id,
        ..Tasks::default()
    };
    kept.with(move || TASKS.with_borrow_mut(|tasks| std::mem::swap(&mut **tasks, &mut own)));
}

pub(crate) fn reset() {
    let gone = TASKS.with_borrow_mut(|tasks| {
        let last = tasks.last;
        let fresh = Tasks {
            last,
            ..Tasks::default()
        };
        std::mem::replace(&mut **tasks, fresh)
    });
    drop(gone);
}

pub(crate) fn is_any_ready() -> bool {
    TASKS.with_borrow(|tasks| !lock(&tasks.ready.tasks).is_empty())
}

pub(crate) fn run_ready() {
    let numbers = TASKS.with_borrow(|tasks| std::mem::take(&mut *lock(&tasks.ready.tasks)));
    for number in numbers {
        let taken = TASKS.with_borrow_mut(|tasks| tasks.running.get_mut(&number)?.take());
        let Some(mut running) = taken else {
            continue;
        };
        running.waker.is_queued.store(false, Ordering::Release);
        let waker = std::task::Waker::from(Arc::clone(&running.waker));
        let owner = running.owner;
        let future = running.future.as_mut();
        let step = || batch(|| future.poll(&mut Context::from_waker(&waker)));
        let done = match owner {
            Some(owner) => owner.run(step),
            None => unowned(step),
        };
        let gone = TASKS.with_borrow_mut(|tasks| match tasks.running.get_mut(&number) {
            Some(place) if done.is_pending() => {
                *place = Some(running);
                None
            }
            _ => {
                tasks.running.remove(&number);
                Some(running)
            }
        });
        drop(gone);
    }
}

/// Completes after a delay.
pub fn sleep(delay: Duration) -> Sleep {
    Sleep {
        until: clock::now() + delay,
        waiting: None,
    }
}

/// The future of a `sleep` call.
#[derive(Debug)]
#[must_use = "it waits for nothing until it is awaited"]
pub struct Sleep {
    until: Instant,
    waiting: Option<(Timer, std::task::Waker)>,
}

impl Future for Sleep {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if let Some((timer, waker)) = &self.waiting {
            if !timer.is_waiting() {
                return Poll::Ready(());
            }
            if waker.will_wake(cx.waker()) {
                return Poll::Pending;
            }
            timer.cancel();
        }
        let waker = cx.waker().clone();
        let timer = timer::at(self.until, {
            let waker = waker.clone();
            move || waker.wake()
        });
        self.waiting = Some((timer, waker));
        Poll::Pending
    }
}

impl Drop for Sleep {
    fn drop(&mut self) {
        if let Some((timer, _)) = self.waiting.take() {
            timer.cancel();
        }
    }
}

//! Futures on the thread of the UI, where signals are: each goes on when what it waits for comes.

use std::cell::RefCell;
use std::future::Future;
use std::mem::ManuallyDrop;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Wake};
use std::time::{Duration, Instant};

use aratu_reactive::{Scope, batch, on_cleanup, owner, unowned};
use aratu_shell::Waker;
use rustc_hash::FxHashMap;

use crate::clock;
use crate::timer::{self, Timer};

/// The tasks that can go on, by number, and who hears that there are some.
#[derive(Default)]
struct Ready {
    tasks: Mutex<Vec<u64>>,
    waker: Mutex<Option<Waker>>,
}

impl Ready {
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

/// Tells, from any thread, that one task can go on; once until it does.
struct Bell {
    task: u64,
    rung: AtomicBool,
    ready: Arc<Ready>,
}

impl Wake for Bell {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        if !self.rung.swap(true, Ordering::AcqRel) {
            self.ready.push(self.task);
        }
    }
}

struct Running {
    future: Pin<Box<dyn Future<Output = ()>>>,
    bell: Arc<Bell>,
    owner: Option<Scope>,
}

/// The number of the last task, and the ones not done yet; one is out of its place while it runs.
#[derive(Default)]
struct Tasks {
    last: u64,
    running: FxHashMap<u64, Option<Running>>,
    ready: Arc<Ready>,
}

thread_local! {
    /// Never dropped: as the thread ends, what the futures hold may need what is gone already.
    static TASKS: RefCell<ManuallyDrop<Tasks>> = RefCell::default();
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Something `spawn` runs; dropping it changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Task(u64);

impl Task {
    /// Drops the future where it is; `false` when it was done already.
    pub fn cancel(self) -> bool {
        let running = TASKS.with_borrow_mut(|tasks| tasks.running.remove(&self.0));
        running.is_some()
    }
}

/// Runs a future on this thread, so that it may hold signals and elements. It is dropped when the
/// scope or the effect it was asked in ends or runs again; one asked in neither runs to its end.
pub fn spawn(future: impl Future<Output = ()> + 'static) -> Task {
    let owner = owner();
    let bell = TASKS.with_borrow_mut(|tasks| {
        tasks.last += 1;
        let bell = Arc::new(Bell {
            task: tasks.last,
            rung: AtomicBool::new(false),
            ready: Arc::clone(&tasks.ready),
        });
        let running = Running {
            future: Box::pin(future),
            bell: Arc::clone(&bell),
            owner,
        };
        tasks.running.insert(bell.task, Some(running));
        bell
    });
    let task = Task(bell.task);
    if owner.is_some() {
        on_cleanup(move || {
            task.cancel();
        });
    }
    bell.wake();
    task
}

/// Has the shell come back when a task of this thread can go on.
pub(crate) fn set_waker(waker: Waker) {
    let ready = TASKS.with_borrow(|tasks| Arc::clone(&tasks.ready));
    *lock(&ready.waker) = Some(waker);
}

/// Whether some task waits only for `run_ready`.
pub(crate) fn is_any_ready() -> bool {
    TASKS.with_borrow(|tasks| !lock(&tasks.ready.tasks).is_empty())
}

/// Takes each task that can go on a step further; what that makes ready waits for the next time.
pub(crate) fn run_ready() {
    let numbers = TASKS.with_borrow(|tasks| std::mem::take(&mut *lock(&tasks.ready.tasks)));
    for number in numbers {
        let taken = TASKS.with_borrow_mut(|tasks| tasks.running.get_mut(&number)?.take());
        let Some(mut running) = taken else {
            continue;
        };
        running.bell.rung.store(false, Ordering::Release);
        let waker = std::task::Waker::from(Arc::clone(&running.bell));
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

/// Is done once `delay` has passed.
pub fn sleep(delay: Duration) -> Sleep {
    Sleep {
        until: clock::now() + delay,
        waiting: None,
    }
}

/// What `sleep` gives.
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
        let (waker, rings) = (cx.waker().clone(), cx.waker().clone());
        let timer = timer::at(self.until, move || rings.wake());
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

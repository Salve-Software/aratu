//! Work off the thread of the UI, by threads that come when there is some and leave after a while.

use std::cell::Cell;
use std::collections::VecDeque;
use std::future::Future;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

type Job = Box<dyn FnOnce() + Send>;

/// The work nobody took yet, how many threads there are, and how many of them wait for some.
struct Queue {
    jobs: VecDeque<Job>,
    threads: usize,
    idle: usize,
}

/// Threads that do work in the order it comes, `most` at once, and leave when none did for a while.
struct Pool {
    queue: Mutex<Queue>,
    more: Condvar,
    most: usize,
    lingers: Duration,
}

/// More threads than there are cores, as much of what they do is to wait for something else.
static POOL: Pool = Pool::new(32, Duration::from_secs(5));

thread_local! {
    static UNDER_WAY: Cell<usize> = const { Cell::new(0) };
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Pool {
    const fn new(most: usize, lingers: Duration) -> Self {
        Self {
            queue: Mutex::new(Queue {
                jobs: VecDeque::new(),
                threads: 0,
                idle: 0,
            }),
            more: Condvar::new(),
            most,
            lingers,
        }
    }

    /// Gives a job to a thread that waits for one, or to a new one while there may be more.
    fn submit(&'static self, job: Job) {
        let mut queue = lock(&self.queue);
        queue.jobs.push_back(job);
        if queue.idle >= queue.jobs.len() || queue.threads == self.most {
            return self.more.notify_one();
        }
        queue.threads += 1;
        drop(queue);
        let thread = std::thread::Builder::new().name("aratu-work".into());
        let begun = thread.spawn(|| self.work());
        begun.expect("a thread to work on");
    }

    fn work(&self) {
        let mut queue = lock(&self.queue);
        loop {
            if let Some(job) = queue.jobs.pop_front() {
                drop(queue);
                job();
                queue = lock(&self.queue);
                continue;
            }
            queue.idle += 1;
            let waited = self.more.wait_timeout(queue, self.lingers);
            let (after, waited) = waited.unwrap_or_else(PoisonError::into_inner);
            queue = after;
            queue.idle -= 1;
            if waited.timed_out() && queue.jobs.is_empty() {
                queue.threads -= 1;
                return;
            }
        }
    }

    fn start<T: Send + 'static>(
        &'static self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Background<T> {
        let place = Arc::new(Mutex::new(Place::Empty(None)));
        let wanted = Arc::downgrade(&place);
        self.submit(Box::new(move || {
            if wanted.strong_count() == 0 {
                return;
            }
            let made = catch_unwind(AssertUnwindSafe(work));
            let Some(place) = wanted.upgrade() else {
                return;
            };
            let before = std::mem::replace(&mut *lock(&place), Place::Full(made));
            if let Place::Empty(Some(waker)) = before {
                waker.wake();
            }
        }));
        UNDER_WAY.set(UNDER_WAY.get() + 1);
        Background {
            place: Some(place),
            here: PhantomData,
        }
    }
}

/// What a piece of work gives, or who waits for it.
enum Place<T> {
    Empty(Option<Waker>),
    Full(std::thread::Result<T>),
}

/// Does `work` on another thread, starting now, and gives what it returns to who awaits it here.
pub fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Background<T> {
    POOL.start(work)
}

/// What `background` gives. Dropping it leaves out work not begun yet, and what any other returns.
#[must_use = "what the work returns goes to who awaits it"]
pub struct Background<T> {
    place: Option<Arc<Mutex<Place<T>>>>,
    here: PhantomData<*const ()>,
}

impl<T> Background<T> {
    fn leave(&mut self) {
        if self.place.take().is_some() {
            UNDER_WAY.set(UNDER_WAY.get() - 1);
        }
    }
}

impl<T> Future for Background<T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let place = self.place.as_ref().expect("a result not given yet");
        let mut held = lock(place);
        if let Place::Empty(waiting) = &mut *held {
            *waiting = Some(cx.waker().clone());
            return Poll::Pending;
        }
        let made = std::mem::replace(&mut *held, Place::Empty(None));
        drop(held);
        self.leave();
        match made {
            Place::Full(Ok(made)) => Poll::Ready(made),
            Place::Full(Err(panic)) => resume_unwind(panic),
            Place::Empty(_) => Poll::Pending,
        }
    }
}

impl<T> Drop for Background<T> {
    fn drop(&mut self) {
        self.leave();
    }
}

/// Whether something is done on another thread for this one, which awaits it.
pub(crate) fn is_under_way() -> bool {
    UNDER_WAY.get() > 0
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::channel;
    use std::time::Instant;

    use super::*;

    fn wait_until(what: impl Fn() -> bool) {
        let began = Instant::now();
        while !what() {
            assert!(began.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn work_nobody_awaits_any_more_is_not_begun() {
        static ONE: Pool = Pool::new(1, Duration::from_secs(5));
        static BEGUN: AtomicUsize = AtomicUsize::new(0);
        let (go, gate) = channel::<()>();
        let first = ONE.start(move || gate.recv());
        let count = || BEGUN.fetch_add(1, Ordering::Relaxed);
        let (dropped, kept) = (ONE.start(count), ONE.start(count));
        drop(dropped);
        go.send(()).expect("work that waits");
        wait_until(|| lock(&ONE.queue).idle == 1);

        assert_eq!(BEGUN.load(Ordering::Relaxed), 1);
        assert!(is_under_way());
        drop((first, kept));
        assert!(!is_under_way());
    }

    #[test]
    fn threads_come_as_there_is_work_and_leave_when_there_is_none() {
        static FEW: Pool = Pool::new(3, Duration::from_millis(20));
        let (go, gate) = channel::<()>();
        let gate = Arc::new(Mutex::new(gate));
        let threads = || lock(&FEW.queue).threads;
        let start = || {
            let gate = Arc::clone(&gate);
            FEW.start(move || lock(&gate).recv())
        };
        let mut works = vec![start()];
        assert_eq!(threads(), 1);
        works.extend((0..4).map(|_| start()));
        assert_eq!(threads(), 3, "no more than it may have");
        for _ in &works {
            go.send(()).expect("work that waits");
        }
        wait_until(|| threads() == 0);

        works.push(start());
        assert_eq!(threads(), 1, "and one comes again");
        go.send(()).expect("work that waits");
    }
}

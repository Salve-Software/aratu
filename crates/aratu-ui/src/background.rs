//! Work on other threads, awaited on the UI thread.

use std::any::type_name_of_val;
use std::collections::VecDeque;
use std::future::Future;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use aratu_shell::{FontFamily, Locale};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::headless::device::{self, Folder};
use crate::host::{environment, labels};
use crate::language::{self, Languages, user};
use crate::listen::{Reply, ask_outside};
use crate::locale::{self, ClockOfTest};
use crate::system::{self, DoesAs};
use crate::tape;
use crate::tape::at_work::{self, AtWork};
use crate::tape::gate::Ticket;

type Job = Box<dyn FnOnce() + Send>;

struct Queue {
    jobs: VecDeque<Job>,
    threads: usize,
    idle: usize,
}

struct Pool {
    queue: Mutex<Queue>,
    job_added: Condvar,
    max_threads: usize,
    idle_timeout: Duration,
}

// What work has to know of the app that began it, which is in the thread locals of that one.
struct OfApp {
    font: Option<&'static FontFamily>,
    languages: Languages,
    locale: Option<Locale>,
    clock: Option<ClockOfTest>,
    does_as: DoesAs,
    folder: Option<Folder>,
    tape: Option<AtWork>,
}

impl OfApp {
    fn here(door: Option<&Ticket>) -> Self {
        Self {
            font: environment::font_of_app(),
            languages: language::of_app(),
            locale: user::locale_of_test(),
            clock: locale::clock_for_work(),
            does_as: system::of_app(),
            folder: device::folder_of_app(),
            tape: at_work::for_work(door),
        }
    }

    fn tell_this_thread(self) {
        if at_work::set(self.tape) {
            language::forget();
            labels::forget_text_system();
        }
        device::set_folder_for_work(self.folder);
        system::set_for_work(self.does_as);
        environment::set_font_of_work(self.font);
        user::set_for_work(self.locale);
        locale::set_clock_for_work(self.clock);
        language::set_for_work(self.languages);
    }
}

// More threads than cores, since most of this work waits for something.
static POOL: Pool = Pool::new(32, Duration::from_secs(5));

thread_local! {
    static GUARDS: Arc<()> = Arc::new(());
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Pool {
    const fn new(max_threads: usize, idle_timeout: Duration) -> Self {
        Self {
            queue: Mutex::new(Queue {
                jobs: VecDeque::new(),
                threads: 0,
                idle: 0,
            }),
            job_added: Condvar::new(),
            max_threads,
            idle_timeout,
        }
    }

    fn submit(&'static self, job: Job) {
        let mut queue = lock(&self.queue);
        queue.jobs.push_back(job);
        if queue.idle >= queue.jobs.len() || queue.threads == self.max_threads {
            return self.job_added.notify_one();
        }
        queue.threads += 1;
        drop(queue);
        let thread = std::thread::Builder::new().name("aratu-work".into());
        thread.spawn(|| self.work()).expect("a thread for the work");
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
            let waited = self.job_added.wait_timeout(queue, self.idle_timeout);
            let (after, waited) = waited.unwrap_or_else(PoisonError::into_inner);
            queue = after;
            queue.idle -= 1;
            if waited.timed_out() && queue.jobs.is_empty() {
                queue.threads -= 1;
                return;
            }
        }
    }

    fn begin(&'static self, work: impl FnOnce() + Send + 'static) {
        let (guard, app) = (work_guard(), OfApp::here(None));
        self.submit(Box::new(move || {
            app.tell_this_thread();
            work();
            drop(guard);
        }));
    }

    fn run<T: Send + 'static>(
        &'static self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Background<T> {
        let place = Arc::new(Mutex::new(Slot::Pending(None)));
        let wanted = Arc::downgrade(&place);
        let guard = work_guard();
        let (ticket, pass) = tape::door_for_own(|| type_name_of_val(&work)).unzip();
        let app = OfApp::here(ticket.as_ref());
        self.submit(Box::new(move || {
            if wanted.strong_count() == 0 {
                return;
            }
            app.tell_this_thread();
            let made = catch_unwind(AssertUnwindSafe(work));
            let Some(place) = wanted.upgrade() else {
                return;
            };
            let before = std::mem::replace(&mut *lock(&place), Slot::Done(made));
            if let Slot::Pending(Some(waker)) = before {
                waker.wake();
            }
            if let Some(pass) = pass {
                pass.arrive();
            }
            drop(guard);
        }));
        Background {
            slot: Some(place),
            ticket,
            not_send: PhantomData,
        }
    }
}

enum Slot<T> {
    Pending(Option<Waker>),
    Done(std::thread::Result<T>),
}

/// Runs `work` on a thread pool. The returned future resolves to its result.
pub fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Background<T> {
    POOL.run(work)
}

/// Runs work on the thread pool that asks the system something, whose answer an app that is played again has
/// from its tape, by this name.
#[doc(hidden)]
pub fn background_outside<T>(name: &str, work: impl FnOnce() -> T + Send + 'static) -> Reply<T>
where
    T: Serialize + DeserializeOwned + Send + 'static,
{
    ask_outside(name, |sender| POOL.begin(move || sender.send(work())))
}

pub(crate) fn begin(work: impl FnOnce() + Send + 'static) {
    POOL.begin(work);
}

/// The future of a `background` call. Dropping it cancels the work if it has not started.
#[must_use = "what the work returns goes to who awaits it"]
pub struct Background<T> {
    slot: Option<Arc<Mutex<Slot<T>>>>,
    ticket: Option<Ticket>,
    not_send: PhantomData<*const ()>,
}

impl<T> Future for Background<T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        if self
            .ticket
            .as_ref()
            .is_some_and(|ticket| !ticket.lets_in(cx, 1))
        {
            return Poll::Pending;
        }
        let place = self.slot.as_ref().expect("a result not given yet");
        let mut held = lock(place);
        if let Slot::Pending(waiting) = &mut *held {
            *waiting = Some(cx.waker().clone());
            return Poll::Pending;
        }
        let made = std::mem::replace(&mut *held, Slot::Pending(None));
        drop(held);
        self.slot = None;
        match made {
            Slot::Done(Ok(made)) => Poll::Ready(made),
            Slot::Done(Err(panic)) => resume_unwind(panic),
            Slot::Pending(_) => Poll::Pending,
        }
    }
}

/// Work in progress on a thread of its own. `Headless::settle` waits until the guard is dropped.
#[derive(Clone, Debug)]
#[must_use = "the work ends when it is dropped"]
pub struct WorkGuard(#[expect(dead_code, reason = "only its count matters")] Arc<()>);

/// Creates a guard for work that does not go through `background`, which has its own.
pub fn work_guard() -> WorkGuard {
    WorkGuard(GUARDS.with(Arc::clone))
}

pub(crate) fn is_any_pending() -> bool {
    GUARDS.with(|guards| Arc::strong_count(guards) > 1)
}

pub(crate) fn wait_until_done(most: Duration) {
    let began = Instant::now();
    while is_any_pending() && began.elapsed() < most {
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::channel;
    use std::time::Instant;

    use super::*;
    use crate::{Date, Headless, Moment, Time, local_time, signal, spawn, text, time_zone};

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
        let first = ONE.run(move || gate.recv());
        let count = || BEGUN.fetch_add(1, Ordering::Relaxed);
        let (dropped, kept) = (ONE.run(count), ONE.run(count));
        drop(dropped);
        go.send(()).expect("work that waits");
        wait_until(|| lock(&ONE.queue).idle == 1);

        assert_eq!(BEGUN.load(Ordering::Relaxed), 1);
        drop((first, kept));
    }

    #[test]
    fn work_has_the_time_of_its_app() {
        let told = signal(None);
        let mut app = Headless::new(100.0, 100.0, 1.0, || text("App"));
        app.set_time_zone("America/Sao_Paulo", -3.0);
        let (day, time) = (Date::new(2026, 5, 4), Time::new(22, 30));
        app.set_local_time(day.expect("a day"), time.expect("a time"));
        app.advance(0.5);
        let clocks = || (Moment::now(), local_time(), time_zone());
        spawn(async move { told.set(Some(background(clocks).await)) });
        app.settle();
        assert_eq!(told.get(), Some(clocks()));
    }

    #[test]
    fn work_that_has_begun_is_pending_until_it_is_done() {
        static ONE: Pool = Pool::new(1, Duration::from_secs(5));
        let ((go, gate), (begin, begun)) = (channel::<()>(), channel());
        assert!(!is_any_pending());
        let work = ONE.run(move || {
            begin.send(()).expect("a test that waits");
            gate.recv()
        });
        begun.recv().expect("work that begins");
        drop(work);
        assert!(is_any_pending(), "nobody awaits it, and it goes on");
        go.send(()).expect("work that waits");
        wait_until_done(Duration::from_secs(10));
        assert!(!is_any_pending());
    }

    #[test]
    fn threads_come_as_there_is_work_and_leave_when_there_is_none() {
        static FEW: Pool = Pool::new(3, Duration::from_millis(20));
        let (go, gate) = channel::<()>();
        let gate = Arc::new(Mutex::new(gate));
        let threads = || lock(&FEW.queue).threads;
        let start = || {
            let gate = Arc::clone(&gate);
            FEW.run(move || lock(&gate).recv())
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

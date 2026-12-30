//! Tasks that begin again in the next process, if the system ended the app before they were done.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use aratu_reactive::{Scope, Signal, owner, signal, unowned};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::saved::{self, saved};
use crate::task::spawn;

type BoxedTask = Pin<Box<dyn Future<Output = ()>>>;

struct Shared {
    name: String,
    task: Box<dyn Fn() -> BoxedTask>,
    owner: Option<Scope>,
    is_running: Signal<bool>,
}

/// A task that `start` begins, and that begins again if the system ended the app before it was done.
#[derive(Clone, Copy)]
pub struct Resumable(Signal<Rc<Shared>>);

/// Describes a task that outlives the process of the app: Android may end it while the user takes a photo
/// for it. The task begins again as it is described, and has what the user chose. `name` is its own.
pub fn resumable<F: Future<Output = ()> + 'static>(
    name: &str,
    task: impl Fn() -> F + 'static,
) -> Resumable {
    let is_running = saved(&key_of(name), false);
    let resumable = Resumable(signal(Rc::new(Shared {
        name: name.to_owned(),
        task: Box::new(move || Box::pin(task())),
        owner: owner(),
        is_running,
    })));
    if is_running.get_untracked() {
        resumable.begin(true);
    }
    resumable
}

impl Resumable {
    /// Begins the task, unless it runs. It ends with the element that it was described in.
    pub fn start(self) {
        let is_running = self.0.with_untracked(|shared| shared.is_running);
        if !is_running.get_untracked() {
            self.begin(false);
        }
    }

    /// Returns whether the task runs. Reactive.
    pub fn is_running(self) -> bool {
        self.0.with_untracked(|shared| shared.is_running).get()
    }

    fn begin(self, is_again: bool) {
        let shared = self.0.with_untracked(Rc::clone);
        let (is_running, owner) = (shared.is_running, shared.owner);
        is_running.set(true);
        let steps = Steps::new(shared.name.clone(), is_again);
        let run = Run {
            work: (shared.task)(),
            steps: Rc::new(steps),
        };
        let run = async move {
            run.await;
            is_running.set(false);
        };
        match owner {
            Some(owner) => owner.run(|| spawn(run)),
            None => unowned(|| spawn(run)),
        };
    }
}

/// Does a part of a `resumable` task, and keeps what comes of it until the task is done, so that a task
/// that begins again has it at once. A task has the same steps in the same order each time.
pub async fn step<T, F>(work: impl FnOnce() -> F) -> T
where
    T: Serialize + DeserializeOwned,
    F: Future<Output = T>,
{
    let Some(around) = CURRENT.with_borrow(Clone::clone) else {
        return work().await;
    };
    let steps = around.next();
    let key = key_of(&steps.name);
    let known = steps.is_again.then(|| saved::take_restored(&key)).flatten();
    let done = if let Some(done) = known {
        done
    } else {
        let run = Run {
            work: Box::pin(work()),
            steps: Rc::new(steps),
        };
        run.await
    };
    let (task, json) = (Rc::downgrade(&around), saved::to_json(&done));
    let is_running = move || task.strong_count() > 0;
    saved::keep(&key, is_running, move || json.clone());
    done
}

fn key_of(name: &str) -> String {
    format!("resumable {name}")
}

// Those of a task, or of a step that has some of its own. Each is named by its number, so that it finds
// what it was given before.
struct Steps {
    name: String,
    is_again: bool,
    count: Cell<usize>,
}

impl Steps {
    fn new(name: String, is_again: bool) -> Self {
        Self {
            name,
            is_again,
            count: Cell::new(0),
        }
    }

    fn next(&self) -> Self {
        let number = self.count.replace(self.count.get() + 1);
        Self::new(format!("{} {number}", self.name), self.is_again)
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Rc<Steps>>> = const { RefCell::new(None) };
}

struct Run<F> {
    work: F,
    steps: Rc<Steps>,
}

impl<F: Future + Unpin> Future for Run<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        let around = CURRENT.replace(Some(Rc::clone(&self.steps)));
        let poll = Pin::new(&mut self.work).poll(cx);
        CURRENT.set(around);
        poll
    }
}

/// The step in which another app is asked for something. That one may answer only the next process, where
/// the step is done again by the same name.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptAsk {
    pub name: String,
    pub is_again: bool,
}

impl KeptAsk {
    pub fn parts(&self) -> (&str, bool) {
        (&self.name, self.is_again)
    }

    /// Returns that of the `step` that runs now, or `None` outside of a `resumable`.
    pub fn current() -> Option<Self> {
        CURRENT.with_borrow(|steps| {
            steps.as_ref().map(|steps| Self {
                name: steps.name.clone(),
                is_again: steps.is_again,
            })
        })
    }
}

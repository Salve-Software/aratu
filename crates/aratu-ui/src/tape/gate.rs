//! Where what other threads have for the app waits until one of its calls begins. So a call sees all of it
//! or nothing, and what it saw can be told.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Waker};
use std::time::{Duration, Instant};

use rustc_hash::FxHashMap;

use super::arrivals::{Arrival, Served};
use super::is_ever_on;
#[cfg(feature = "hosted")]
use crate::apps::Kept;

static OUTSIDES: Mutex<Vec<(u32, Arc<Outside>)>> = Mutex::new(Vec::new());

#[derive(Default)]
struct Outside {
    waiting: Mutex<Vec<Arrival>>,
    has_come: Condvar,
    waker: Mutex<Option<aratu_shell::Waker>>,
}

pub(super) type Take = Box<dyn FnMut(What) -> bool>;

pub(super) enum What {
    Told(Vec<u8>),
    Served(Served),
}

#[derive(Default)]
struct Awaited {
    let_in: usize,
    waker: Option<Waker>,
    take: Option<Take>,
}

pub(super) struct Gate {
    number: u32,
    outside: Arc<Outside>,
    awaited: FxHashMap<u64, Awaited>,
    opened: u64,
    opened_on_tape: FxHashMap<String, VecDeque<u64>>,
    is_playing: bool,
}

thread_local! {
    static GATE: RefCell<Option<Gate>> = const { RefCell::new(None) };
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with<R>(f: impl FnOnce(&mut Gate) -> R) -> Option<R> {
    if !is_ever_on() {
        return None;
    }
    GATE.with_borrow_mut(|gate| gate.as_mut().map(f))
}

impl Gate {
    fn new(is_playing: bool) -> Self {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let number = LAST.fetch_add(1, Ordering::Relaxed);
        let outside = Arc::default();
        lock(&OUTSIDES).push((number, Arc::clone(&outside)));
        Self {
            number,
            outside,
            awaited: FxHashMap::default(),
            opened: 0,
            opened_on_tape: FxHashMap::default(),
            is_playing,
        }
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        lock(&OUTSIDES).retain(|(number, _)| *number != self.number);
    }
}

pub(super) fn build(is_playing: bool) {
    GATE.set(Some(Gate::new(is_playing)));
}

pub(super) fn tear_down() {
    drop(GATE.take());
}

#[cfg(feature = "hosted")]
pub(super) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&GATE, None);
}

pub(crate) fn set_waker(waker: aratu_shell::Waker) {
    with(|gate| *lock(&gate.outside.waker) = Some(waker));
}

pub(crate) struct Ticket(u64);

#[derive(Clone, Copy)]
pub(crate) struct Pass {
    gate: u32,
    door: u64,
}

pub(super) fn open(name: &str, take: Option<Take>) -> (Ticket, Pass) {
    let opened = with(|gate| {
        gate.opened += 1;
        let door = if gate.is_playing {
            let taped = gate.opened_on_tape.get_mut(name);
            let taped = taped.and_then(VecDeque::pop_front);
            taped.unwrap_or(u64::MAX - gate.opened)
        } else {
            gate.opened
        };
        let awaited = Awaited {
            take,
            ..Awaited::default()
        };
        gate.awaited.insert(door, awaited);
        let gate = gate.number;
        (Ticket(door), Pass { gate, door })
    });
    opened.expect("a gate")
}

pub(super) fn learn_doors(doors: &[(u64, String)]) {
    with(|gate| {
        for (number, name) in doors {
            let same = gate.opened_on_tape.entry(name.clone()).or_default();
            same.push_back(*number);
        }
    });
}

impl Ticket {
    pub(super) fn door(&self) -> u64 {
        self.0
    }

    pub(crate) fn count(&self) -> usize {
        let count = with(|gate| gate.awaited.get(&self.0).map(|awaited| awaited.let_in));
        count.flatten().unwrap_or(usize::MAX)
    }

    pub(crate) fn lets_in(&self, cx: &Context<'_>, count: usize) -> bool {
        let is_there = self.count() >= count;
        if !is_there {
            with(|gate| {
                if let Some(awaited) = gate.awaited.get_mut(&self.0) {
                    awaited.waker = Some(cx.waker().clone());
                }
            });
        }
        is_there
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let gone = with(|gate| gate.awaited.remove(&self.0));
        drop(gone);
    }
}

fn outside_of(gate: u32) -> Option<Arc<Outside>> {
    let outsides = lock(&OUTSIDES);
    let own = outsides.iter().find(|(number, _)| *number == gate)?;
    Some(Arc::clone(&own.1))
}

impl Pass {
    pub(crate) fn arrive(self) {
        self.bring(Arrival::Made(self.door));
    }

    pub(crate) fn tell(self, told: Vec<u8>) {
        self.bring(Arrival::Told(self.door, told));
    }

    pub(super) fn serve(self, served: Served) {
        self.bring(Arrival::Served(self.door, served));
    }

    fn bring(self, arrival: Arrival) {
        if !is_ever_on() {
            return;
        }
        let Some(outside) = outside_of(self.gate) else {
            return;
        };
        lock(&outside.waiting).push(arrival);
        outside.has_come.notify_all();
        if let Some(waker) = &*lock(&outside.waker) {
            waker.wake();
        }
    }
}

fn admit(door: u64, what: Option<What>) -> bool {
    let take = with(|gate| Some(gate.awaited.get_mut(&door)?.take.take()));
    let Some(mut take) = take.flatten() else {
        return false;
    };
    let is_read = match (take.as_mut(), what) {
        (Some(take), Some(what)) => take(what),
        _ => true,
    };
    let waker = with(|gate| {
        let awaited = gate.awaited.get_mut(&door)?;
        awaited.take = take;
        awaited.let_in += usize::from(is_read);
        awaited.waker.take()
    });
    if let Some(waker) = waker.flatten() {
        waker.wake();
    }
    true
}

fn enter(arrival: Arrival) -> bool {
    match arrival {
        Arrival::Made(door) => admit(door, None),
        Arrival::Told(door, told) => admit(door, Some(What::Told(told))),
        Arrival::Served(door, served) => admit(door, Some(What::Served(served))),
        Arrival::Image(_) => false,
    }
}

pub(super) fn let_all_in(mut tell: impl FnMut(&Arrival)) {
    loop {
        let waiting = with(|gate| std::mem::take(&mut *lock(&gate.outside.waiting)));
        let waiting = waiting.unwrap_or_default();
        if waiting.is_empty() {
            return;
        }
        for arrival in waiting {
            if arrival.door().is_some_and(is_awaited) {
                tell(&arrival);
                enter(arrival);
            }
        }
    }
}

fn is_awaited(door: u64) -> bool {
    with(|gate| gate.awaited.contains_key(&door)) == Some(true)
}

pub(super) fn let_in(arrival: Arrival, longest: Duration) -> bool {
    match arrival {
        Arrival::Made(door) => comes_again(door, longest) && admit(door, None),
        other => enter(other),
    }
}

fn comes_again(door: u64, longest: Duration) -> bool {
    let outside = with(|gate| {
        let is_awaited = gate.awaited.contains_key(&door);
        is_awaited.then(|| Arc::clone(&gate.outside))
    });
    let Some(outside) = outside.flatten() else {
        return false;
    };
    let until = Instant::now() + longest;
    let mut waiting = lock(&outside.waiting);
    loop {
        let made = Arrival::Made(door);
        if let Some(at) = waiting.iter().position(|arrival| *arrival == made) {
            waiting.remove(at);
            return true;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        let woken = outside.has_come.wait_timeout(waiting, left);
        waiting = woken.unwrap_or_else(PoisonError::into_inner).0;
    }
}

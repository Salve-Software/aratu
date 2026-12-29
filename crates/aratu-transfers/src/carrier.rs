//! Transfers that this process carries by itself: a few at a time, each on a thread that takes the next one once
//! it is there or has to rest.

#[cfg(any(target_os = "android", test))]
pub(crate) mod jobs;

use std::mem;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use aratu_ui::net::{Error, RequestHandle, http};
use aratu_ui::{ReplySender, Sender};

use crate::center::{News, Step};
use crate::engine::{Break, Outcome, Told, receiver, request_for};
use crate::patience::Patience;
use crate::platform;
use crate::record::{End, Id, Record, Start};
use crate::store::Store;

const AT_ONCE: usize = 3;
const UNTIL_TOLD: Duration = Duration::from_mins(1);

struct Load {
    start: Start,
    record: Record,
    store: Store,
    patience: Patience,
    not_before: Instant,
    is_on_its_way: bool,
    is_let_go: bool,
    request: Option<RequestHandle>,
    waiting: Vec<ReplySender<()>>,
}

struct Carrier {
    loads: Vec<Load>,
    threads: usize,
    is_offline: bool,
    listeners: Vec<Sender<News>>,
}

#[derive(Default)]
struct Left {
    outcome: Option<Outcome>,
    is_gone: bool,
}

#[derive(Default)]
struct Receiving {
    left: Mutex<Left>,
    is_over: Condvar,
}

struct UntilItIsGone(Arc<Receiving>);

impl Receiving {
    fn left(&self) -> MutexGuard<'_, Left> {
        self.left.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait(&self) -> Option<Outcome> {
        let is_there = |left: &mut Left| !left.is_gone;
        let gone = self.is_over.wait_while(self.left(), is_there);
        gone.unwrap_or_else(PoisonError::into_inner).outcome.take()
    }
}

impl Drop for UntilItIsGone {
    fn drop(&mut self) {
        self.0.left().is_gone = true;
        self.0.is_over.notify_one();
    }
}

static CARRIER: Mutex<Carrier> = Mutex::new(Carrier {
    loads: Vec::new(),
    threads: 0,
    is_offline: false,
    listeners: Vec::new(),
});
static CHANGED: Condvar = Condvar::new();

// Nobody writes to the disk with it, as the thread of the app takes it too.
fn lock() -> MutexGuard<'static, Carrier> {
    CARRIER.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Carrier {
    fn load(&mut self, id: Id) -> Option<&mut Load> {
        self.loads.iter_mut().find(|load| load.start.id == id)
    }

    fn take(&mut self, id: Id) -> Option<Load> {
        let at = self.loads.iter().position(|load| load.start.id == id)?;
        Some(self.loads.remove(at))
    }

    fn next_to_carry(&mut self) -> Option<&mut Load> {
        let resting = self.loads.iter_mut().filter(|load| !load.is_on_its_way);
        resting.min_by_key(|load| load.not_before)
    }

    fn add(&mut self, store: Store, record: &Record) {
        let start = record.start();
        if let Some(load) = self.load(start.id) {
            load.is_let_go &= load.start != start;
            return;
        }
        self.loads.push(Load {
            start,
            record: record.clone(),
            store,
            patience: Patience::default(),
            not_before: Instant::now(),
            is_on_its_way: false,
            is_let_go: false,
            request: None,
            waiting: Vec::new(),
        });
        if self.threads < AT_ONCE {
            let named = thread::Builder::new().name("aratu-transfers".into());
            self.threads += usize::from(named.spawn(work).is_ok());
        }
        CHANGED.notify_all();
    }

    fn let_go(
        &mut self,
        id: Id,
        over: Option<ReplySender<()>>,
    ) -> (Option<RequestHandle>, Option<Load>) {
        let Some(load) = self.load(id) else {
            return (None, None);
        };
        load.is_let_go = true;
        load.waiting.extend(over);
        let (is_on_its_way, request) = (load.is_on_its_way, load.request.take());
        let gone = (!is_on_its_way).then(|| self.take(id));
        CHANGED.notify_all();
        (request, gone.flatten())
    }

    fn set_online(&mut self, is_there: bool) {
        if mem::replace(&mut self.is_offline, !is_there) && is_there {
            for load in &mut self.loads {
                (load.patience, load.not_before) = (Patience::default(), Instant::now());
            }
        }
        CHANGED.notify_all();
    }
}

fn tell(start: Start, step: Step) {
    let mut carrier = lock();
    if let (Step::Moved(bytes), Some(load)) = (&step, carrier.load(start.id)) {
        load.record.bytes = *bytes;
    }
    carrier.listeners.retain(Sender::is_heard);
    for listener in &carrier.listeners {
        let step = step.clone();
        listener.send(News { start, step });
    }
}

pub(crate) fn listen(words: Sender<News>) {
    lock().listeners.push(words);
}

#[cfg(not(target_os = "android"))]
pub(crate) fn begin(store: Store, record: &Record) {
    lock().add(store, record);
}

// Who waits is told once nobody writes to the files of the transfer any more.
pub(crate) fn halt(id: Id, over: ReplySender<()>) {
    let cancelled = lock().let_go(id, Some(over));
    drop(cancelled);
}

pub(crate) fn network_changed(is_there: bool) {
    lock().set_online(is_there);
}

fn work() {
    let mut carrier = lock();
    loop {
        let is_offline = carrier.is_offline;
        let Some(load) = carrier.next_to_carry() else {
            carrier.threads -= 1;
            return;
        };
        let rest = load.not_before.saturating_duration_since(Instant::now());
        if is_offline || !rest.is_zero() {
            let most = if is_offline { UNTIL_TOLD } else { rest };
            let waited = CHANGED.wait_timeout(carrier, most);
            carrier = waited.unwrap_or_else(PoisonError::into_inner).0;
            continue;
        }
        load.is_on_its_way = true;
        let (start, store) = (load.start, load.store.clone());
        drop(carrier);
        carry(&store, start);
        CHANGED.notify_all();
        carrier = lock();
    }
}

fn carry(store: &Store, start: Start) {
    let end = match one_try(store, start) {
        None => None,
        Some(Outcome::Ended(end)) => Some(end),
        Some(Outcome::Broke(Break { why, wait })) => {
            if is_tried_again(start, wait.unwrap_or_default()) {
                return tell(start, Step::Waits);
            }
            Some(why)
        }
    };
    if let Some(end) = end {
        store.end(start, &end);
        tell(start, Step::Ended(end));
    }
    let gone = lock().take(start.id);
    if let Some(load) = gone {
        platform::tidy(load.record.terms());
    }
}

fn one_try(store: &Store, start: Start) -> Option<Outcome> {
    let record = store.under_way(start)?;
    let before = store.length_of_part(start.id);
    let receiving = Arc::new(Receiving::default());
    let own = UntilItIsGone(Arc::clone(&receiving));
    let tell_here = move |word| match word {
        Told::Moved(bytes) => tell(start, Step::Moved(bytes)),
        Told::Over(over) => own.0.left().outcome = Some(over),
    };
    let receiver = receiver(store.clone(), &record, Box::new(tell_here));
    keep(start.id, http()(request_for(store, &record), receiver));
    let outcome = receiving.wait();
    let mut carrier = lock();
    let load = carrier.load(start.id)?;
    if load.is_let_go {
        return None;
    }
    if store.length_of_part(start.id) > before {
        load.patience = Patience::default();
    }
    let given_up = End::Failed(Error::Other("the request was given up".into()));
    let lost = Outcome::Broke(Break {
        why: given_up,
        wait: None,
    });
    Some(outcome.unwrap_or(lost))
}

fn keep(id: Id, request: RequestHandle) {
    let mut carrier = lock();
    let load = carrier.load(id).filter(|load| !load.is_let_go);
    let unwanted = match load {
        Some(load) => load.request.replace(request),
        None => Some(request),
    };
    drop(carrier);
    drop(unwanted);
}

fn is_tried_again(start: Start, wait: Duration) -> bool {
    let mut carrier = lock();
    let is_offline = carrier.is_offline;
    let Some(load) = carrier.load(start.id).filter(|load| !load.is_let_go) else {
        return false;
    };
    let pause = if is_offline {
        Some(Duration::ZERO)
    } else {
        load.patience.pause()
    };
    if let Some(pause) = pause {
        load.is_on_its_way = false;
        load.not_before = Instant::now() + pause.max(wait);
    }
    pause.is_some()
}

#[cfg(all(test, target_vendor = "apple"))]
mod tests;

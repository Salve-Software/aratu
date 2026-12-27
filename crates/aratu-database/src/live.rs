//! Queries whose results follow the changes of the tables.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aratu_ui::{Fixed, Headless, Reactive, Signal, effect, listen, on_cleanup, signal};
use serde::de::DeserializeOwned;

use crate::store::{RowsHasher, Store};
use crate::worker::LiveQuery;
use crate::{Database, Params};

// About a frame: a list is there the first time it is drawn, unless the database is busy.
const FIRST_ROWS_TIMEOUT: Duration = Duration::from_millis(12);
const TIMEOUT_IN_TESTS: Duration = Duration::from_secs(1);

thread_local! {
    static ARE_LATE_IN_TESTS: Cell<bool> = const { Cell::new(false) };
}

/// Lets each live query of a headless app begin with no rows, for tests, and get them a moment later. On
/// a phone that happens when the disk takes more than 12 ms.
pub fn delay_first_rows() {
    ARE_LATE_IN_TESTS.set(true);
}

/// Fixed parameters, or a closure that reads signals.
pub trait LiveParams<Kind> {
    #[doc(hidden)]
    fn into_closure(self) -> Box<dyn Fn() -> Params>;
}

impl<P: Into<Params>> LiveParams<Fixed> for P {
    fn into_closure(self) -> Box<dyn Fn() -> Params> {
        let params = self.into();
        Box::new(move || params.clone())
    }
}

impl<P: Into<Params>, F: Fn() -> P + 'static> LiveParams<Reactive> for F {
    fn into_closure(self) -> Box<dyn Fn() -> Params> {
        Box::new(move || self().into())
    }
}

enum State<T> {
    Awaited,
    Arrived(Vec<T>),
    Late,
}

struct FirstRows<T> {
    state: Mutex<State<T>>,
    arrived: Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T> FirstRows<T> {
    fn new() -> Arc<Self> {
        let state = if ARE_LATE_IN_TESTS.get() {
            State::Late
        } else {
            State::Awaited
        };
        Arc::new(Self {
            state: Mutex::new(state),
            arrived: Condvar::new(),
        })
    }

    fn offer(&self, rows: Vec<T>) -> Result<(), Vec<T>> {
        let mut state = lock(&self.state);
        if !matches!(*state, State::Awaited) {
            return Err(rows);
        }
        *state = State::Arrived(rows);
        self.arrived.notify_one();
        Ok(())
    }

    fn wait(&self) -> Vec<T> {
        let state = lock(&self.state);
        let is_awaited = |state: &mut State<T>| matches!(state, State::Awaited);
        let timeout = if Headless::is_running() {
            TIMEOUT_IN_TESTS
        } else {
            FIRST_ROWS_TIMEOUT
        };
        let waited = (self.arrived).wait_timeout_while(state, timeout, is_awaited);
        let (mut state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        match std::mem::replace(&mut *state, State::Late) {
            State::Arrived(rows) => rows,
            State::Awaited | State::Late => Vec::new(),
        }
    }
}

pub(crate) fn live<T: DeserializeOwned + Send + 'static>(
    database: &Database,
    sql: &str,
    params: Box<dyn Fn() -> Params>,
) -> Signal<Vec<T>> {
    static LAST_ID: AtomicU64 = AtomicU64::new(0);
    let id = LAST_ID.fetch_add(1, Ordering::Relaxed);
    let first = FirstRows::new();
    let rows = signal(Vec::new());
    let sender = listen(move |new| rows.update(|rows| *rows = new));

    let deliver = {
        let first = Arc::clone(&first);
        move |rows| {
            if let Err(rows) = first.offer(rows) {
                sender.send(rows);
            }
        }
    };
    let sql: Arc<str> = sql.into();
    let watcher = database.clone();
    effect(move || {
        let (sql, params, deliver) = (Arc::clone(&sql), params(), deliver.clone());
        watcher.send(move |worker| {
            worker.remove_live(id);
            let mut last_hash = None;
            let tables = worker.store.as_mut().ok();
            let tables = tables.and_then(|store| store.tables_read_by(&sql).ok());
            worker.add_live(LiveQuery {
                id,
                tables: tables.unwrap_or_default(),
                run: Box::new(move |store| {
                    if let Some(rows) = changed_rows(store, &sql, &params, &mut last_hash) {
                        deliver(rows);
                    }
                }),
            });
        });
    });
    let watcher = database.clone();
    on_cleanup(move || watcher.send(move |worker| worker.remove_live(id)));

    let first = first.wait();
    if !first.is_empty() {
        rows.set_untracked(first);
    }
    rows
}

fn changed_rows<T: DeserializeOwned>(
    store: &mut Store,
    sql: &str,
    params: &Params,
    last_hash: &mut Option<u64>,
) -> Option<Vec<T>> {
    let mut hasher = RowsHasher::default();
    let rows = store.query(sql, params, |row| hasher.add(row));
    match rows {
        Ok(rows) => {
            let hash = Some(hasher.finish());
            let is_changed = *last_hash != hash;
            *last_hash = hash;
            is_changed.then_some(rows)
        }
        Err(error) => {
            eprintln!("the live query `{sql}` failed: {error}");
            None
        }
    }
}

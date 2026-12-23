//! The thread of a database: the statements in their order, and the live queries that follow them.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use aratu_ui::WorkGuard;

use crate::Error;
use crate::store::Store;

const LONGEST_BURST: Duration = Duration::from_millis(8);

pub(crate) type Job = Box<dyn FnOnce(&mut Worker) + Send>;

pub(crate) struct LiveQuery {
    pub(crate) id: u64,
    pub(crate) tables: BTreeSet<String>,
    pub(crate) run: Box<dyn FnMut(&mut Store)>,
}

pub(crate) struct Worker {
    pub(crate) store: Result<Store, Error>,
    live: Vec<LiveQuery>,
    answers: Vec<Box<dyn FnOnce()>>,
    guards: Vec<WorkGuard>,
}

impl Worker {
    pub(crate) fn open(path: Option<&Path>, migrations: &[&str]) -> Self {
        let store = Store::open(path, migrations);
        let store = store.map_err(|error| match error {
            Error::Open(_) => error,
            other => Error::Open(other.to_string()),
        });
        if let Err(error) = &store {
            eprintln!("{error}");
        }
        Self {
            store,
            live: Vec::new(),
            answers: Vec::new(),
            guards: Vec::new(),
        }
    }

    pub(crate) fn run(mut self, jobs: &Receiver<Job>) {
        while let Ok(job) = jobs.recv() {
            job(&mut self);
            let start = Instant::now();
            while start.elapsed() < LONGEST_BURST
                && let Ok(job) = jobs.try_recv()
            {
                job(&mut self);
            }
            self.refresh();
            self.answers.drain(..).for_each(|answer| answer());
            self.guards.clear();
        }
    }

    fn refresh(&mut self) {
        let Ok(store) = &mut self.store else {
            return;
        };
        let changed = store.take_changed();
        let is_new_schema = changed.contains("sqlite_master");
        for query in &mut self.live {
            if is_new_schema || !query.tables.is_disjoint(&changed) {
                (query.run)(store);
            }
        }
    }

    // After the live queries, so that who waits for a change finds them up to date.
    pub(crate) fn answer_later(&mut self, answer: impl FnOnce() + 'static) {
        self.answers.push(Box::new(answer));
    }

    pub(crate) fn keep(&mut self, guard: WorkGuard) {
        self.guards.push(guard);
    }

    pub(crate) fn add_live(&mut self, mut query: LiveQuery) {
        if let Ok(store) = &mut self.store {
            (query.run)(store);
            self.live.push(query);
        }
    }

    pub(crate) fn remove_live(&mut self, id: u64) {
        self.live.retain(|query| query.id != id);
    }
}

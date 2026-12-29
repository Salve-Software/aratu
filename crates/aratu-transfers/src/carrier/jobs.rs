//! What a job of the system does for the transfers of its terms: it begins those that nobody carries yet, and
//! keeps the process while there are some.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::{CHANGED, Carrier, Load, lock, tell};
use crate::center::Step;
use crate::record::{Record, Terms};
use crate::store::Store;

const BETWEEN_WORDS: Duration = Duration::from_secs(1);

// For what a job is there at the moment. Who asks has the lock of the carrier, so that nothing is added in between.
static ATTENDED: Mutex<Vec<Terms>> = Mutex::new(Vec::new());

fn attended() -> MutexGuard<'static, Vec<Terms>> {
    ATTENDED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Attended {
    pub(crate) thousandths: Option<u16>,
    pub(crate) title: String,
}

impl Carrier {
    fn of(&self, terms: Terms) -> impl Iterator<Item = &Load> + Clone {
        let loads = self.loads.iter();
        loads.filter(move |load| load.record.terms() == terms)
    }

    fn all_of(&self, terms: Terms) -> Option<Attended> {
        let records = self.of(terms).map(|load| &load.record);
        let others = records.clone().count().checked_sub(1)?;
        let done: u64 = records.clone().map(|record| record.bytes.done).sum();
        let whole: Option<u64> = records.clone().map(|record| record.bytes.whole).sum();
        let whole = whole.filter(|whole| *whole > 0);
        let title = records.clone().find_map(|record| record.title.as_deref());
        let title = title.unwrap_or_default();
        Some(Attended {
            thousandths: whole.map(|whole| (done.min(whole) * 1_000 / whole) as u16),
            title: match others {
                0 => title.into(),
                _ => format!("{title} +{others}"),
            },
        })
    }
}

pub(crate) fn is_attended(terms: Terms) -> bool {
    let _nothing_is_added = lock();
    attended().contains(&terms)
}

// One that may only go by a network that costs nothing waits for the job, which begins where there is one.
// Returns whether a job is there for it.
pub(crate) fn begin_with_a_job(store: Store, record: &Record) -> bool {
    let mut carrier = lock();
    let is_attended = attended().contains(&record.terms());
    if is_attended || !record.is_unmetered {
        carrier.add(store, record);
    }
    is_attended
}

pub(crate) fn attend(store: &Store, terms: Terms) -> Option<Attended> {
    let mut carrier = lock();
    let is_known = attended().contains(&terms);
    if is_known {
        let are_some = |carrier: &mut Carrier| carrier.of(terms).next().is_some();
        let waited = CHANGED.wait_timeout_while(carrier, BETWEEN_WORDS, are_some);
        carrier = waited.unwrap_or_else(PoisonError::into_inner).0;
    } else {
        attended().push(terms);
        drop(carrier);
        let records = store.all_under_way();
        carrier = lock();
        carrier.set_online(true);
        for record in records.iter().filter(|record| record.terms() == terms) {
            carrier.add(store.clone(), record);
        }
    }
    let told = carrier.all_of(terms);
    if told.is_none() {
        attended().retain(|attended| *attended != terms);
    }
    told
}

pub(crate) fn leave(terms: Terms, is_offline: bool) {
    let mut carrier = lock();
    attended().retain(|attended| *attended != terms);
    if !terms.is_unmetered {
        if is_offline {
            carrier.set_online(false);
        }
        return;
    }
    let starts: Vec<_> = carrier.of(terms).map(|load| load.start).collect();
    let cancelled = starts.iter().map(|start| carrier.let_go(start.id, None));
    let cancelled: Vec<_> = cancelled.collect();
    drop(carrier);
    drop(cancelled);
    for start in starts {
        tell(start, Step::Waits);
    }
}

pub(crate) fn stop(store: &Store, terms: Terms) {
    let under_way = store.all_under_way().into_iter();
    for record in under_way.filter(|record| record.terms() == terms) {
        let start = record.start();
        store.change(start, |record| record.is_wanted = false);
        let cancelled = lock().let_go(start.id, None);
        drop(cancelled);
        tell(start, Step::Stopped);
    }
}

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jni::sys::jlong;

type Entry<T> = Arc<Mutex<Option<T>>>;

pub(super) struct Registry<T> {
    next: AtomicI64,
    entries: Mutex<BTreeMap<jlong, Entry<T>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T> Registry<T> {
    pub(super) const fn new() -> Self {
        Self {
            next: AtomicI64::new(0),
            entries: Mutex::new(BTreeMap::new()),
        }
    }

    pub(super) fn add(&self, value: T) -> jlong {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        lock(&self.entries).insert(id, Arc::new(Mutex::new(Some(value))));
        id
    }

    pub(super) fn with<R>(&self, id: jlong, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let entry = Arc::clone(lock(&self.entries).get(&id)?);
        let mut value = lock(&entry);
        value.as_mut().map(f)
    }

    pub(super) fn take(&self, id: jlong) -> Option<T> {
        let entry = lock(&self.entries).remove(&id)?;
        lock(&entry).take()
    }

    pub(super) fn remove(&self, id: jlong) -> bool {
        let entry = lock(&self.entries).remove(&id);
        entry.is_some()
    }
}

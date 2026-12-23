//! Signals whose values are kept encrypted, by the key store of the system.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_ui::{Headless, Signal, background, effect, signal, spawn, unowned};

#[cfg(target_vendor = "apple")]
use crate::keychain as store;
#[cfg(not(target_vendor = "apple"))]
use crate::platform as store;

type Values = BTreeMap<String, Option<String>>;

struct Vault {
    pending: Mutex<Values>,
    writing: Mutex<()>,
}

static VAULT: Vault = Vault {
    pending: Mutex::new(BTreeMap::new()),
    writing: Mutex::new(()),
};

thread_local! {
    static SECRETS: RefCell<BTreeMap<String, Signal<Option<String>>>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// A signal whose value is kept in the keychain or key store of the system, for tokens and
/// passwords. The same key gives the same signal everywhere. Setting `None` deletes the value.
pub fn secret(key: &str) -> Signal<Option<String>> {
    if let Some(known) = SECRETS.with_borrow(|secrets| secrets.get(key).copied()) {
        return known;
    }
    let stored = if Headless::is_running() {
        None
    } else {
        store::read_secret(key)
    };
    let key = key.to_owned();
    unowned(|| {
        let value = signal(stored);
        SECRETS.with_borrow_mut(|secrets| secrets.insert(key.clone(), value));
        let mut is_mounting = true;
        effect(move || {
            let value = value.get();
            if !std::mem::take(&mut is_mounting) && !Headless::is_running() {
                VAULT.keep(key.clone(), value);
            }
        });
        value
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Vault {
    fn keep(&'static self, key: String, value: Option<String>) {
        lock(&self.pending).insert(key, value);
        unowned(|| spawn(async { background(|| self.write_pending(store::write_secret)).await }));
    }

    fn write_pending(&self, write: impl Fn(&str, Option<&str>)) {
        let _writing = lock(&self.writing);
        let pending = std::mem::take(&mut *lock(&self.pending));
        for (key, value) in pending {
            write(&key, value.as_deref());
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::column;

    use super::*;

    #[test]
    fn only_the_last_value_of_a_key_is_written() {
        let vault = Vault {
            pending: Mutex::default(),
            writing: Mutex::default(),
        };
        let values = [("token", Some("old")), ("pin", Some("1")), ("token", None)];
        for (key, value) in values {
            lock(&vault.pending).insert(key.into(), value.map(String::from));
        }
        let written = RefCell::new(Vec::new());
        let write = |key: &str, value: Option<&str>| {
            written
                .borrow_mut()
                .push((key.to_owned(), value.map(String::from)));
        };
        vault.write_pending(write);
        vault.write_pending(write);
        let expected = [("pin", Some("1")), ("token", None)];
        let expected = expected.map(|(key, value)| (key.to_owned(), value.map(String::from)));
        assert_eq!(*written.borrow(), expected);
    }

    #[test]
    fn a_key_has_one_signal_everywhere() {
        let _app = Headless::new(100.0, 100.0, 1.0, column);
        assert_eq!(secret("token").get(), None);
        secret("token").set(Some("low tide".into()));
        assert_eq!(secret("token").get().as_deref(), Some("low tide"));
        assert_eq!(secret("other").get(), None);
    }
}

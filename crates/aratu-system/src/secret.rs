//! Signals whose values are kept encrypted, by the key store of the system.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_ui::{
    Headless, Signal, background, effect, fact, is_played, launch_number, signal, spawn, unowned,
};

use crate::data_directory;
#[cfg(target_vendor = "apple")]
use crate::keychain as store;
#[cfg(not(target_vendor = "apple"))]
use crate::platform as store;

type Values = BTreeMap<String, Option<String>>;
type Signals = BTreeMap<(String, u32), Signal<Option<String>>>;

struct Vault {
    pending: Mutex<Values>,
    writing: Mutex<()>,
}

static VAULT: Vault = Vault {
    pending: Mutex::new(BTreeMap::new()),
    writing: Mutex::new(()),
};

thread_local! {
    static SECRETS: RefCell<Signals> = const { RefCell::new(BTreeMap::new()) };
}

/// A signal whose value is kept in the keychain or key store of this phone, for tokens and passwords, and gets
/// to no other one. The same key gives the same signal everywhere. Setting `None` deletes the value.
pub fn secret(key: &str) -> Signal<Option<String>> {
    let place = (key.to_owned(), launch_number());
    if let Some(known) = SECRETS.with_borrow(|secrets| secrets.get(&place).copied()) {
        return known;
    }
    let stored = if Headless::is_asked() {
        secrets_of_test().remove(key)
    } else {
        read(key)
    };
    let key = key.to_owned();
    unowned(|| {
        let value = signal(stored);
        SECRETS.with_borrow_mut(|secrets| secrets.insert(place, value));
        let mut is_mounting = true;
        effect(move || {
            let value = value.get();
            if std::mem::take(&mut is_mounting) {
                return;
            }
            if Headless::is_running() {
                keep_in_test(&key, value);
            } else {
                VAULT.keep(key.clone(), value);
            }
        });
        value
    })
}

// The tape of an app only has whether there was one, and what is played gets another in its place.
fn read(key: &str) -> Option<String> {
    let stored = (!is_played()).then(|| store::read_secret(key)).flatten();
    let is_there = fact(
        || format!("there is a secret for {key}"),
        || stored.is_some(),
    );
    stored.or_else(|| is_there.then(|| "private".into()))
}

fn file_of_test() -> PathBuf {
    data_directory().join("secrets.json")
}

fn secrets_of_test() -> BTreeMap<String, String> {
    let json = fs::read(file_of_test()).unwrap_or_default();
    serde_json::from_slice(&json).unwrap_or_default()
}

fn keep_in_test(key: &str, value: Option<String>) {
    let mut secrets = secrets_of_test();
    secrets.remove(key);
    secrets.extend(value.map(|value| (key.to_owned(), value)));
    let json = serde_json::to_vec(&secrets).expect("texts are written as JSON");
    fs::write(file_of_test(), json).expect("the folder of a test can be written in");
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
    use aratu_ui::{Config, column, text};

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

    #[test]
    fn a_secret_is_there_when_the_app_opens_again_until_it_is_deleted() {
        let run = || {
            aratu_ui::run(Config::default(), || {
                let token = secret("token");
                let next = move || token.update(|it| *it = it.is_none().then(|| "low tide".into()));
                text(move || token.get().unwrap_or("none".into())).on_tap(next)
            })
        };
        let mut app = Headless::launch(run);
        app.tap("none");
        app.relaunch(run);
        app.tap("low tide");
        app.relaunch(run);
        assert!(app.find("none").is_some());
    }
}

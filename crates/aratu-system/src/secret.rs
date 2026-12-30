//! Signals whose values are kept encrypted, by the key store of the system.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_ui::{
    AppState, Headless, Signal, app_state, background, effect, fact, is_played, launch_number,
    signal, spawn, unowned,
};

use crate::StorageErrorKind::{SecretNotKept, SecretNotRead};
#[cfg(target_vendor = "apple")]
use crate::keychain as store;
#[cfg(not(target_vendor = "apple"))]
use crate::platform as store;
use crate::storage_error::{known, note, tell};
use crate::{data_directory, test_phone};

type Values = BTreeMap<String, Option<String>>;
type Kept = Result<(), String>;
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
    if let Some(known) = of_launch(&place) {
        return known;
    }
    let stored = if Headless::is_asked() {
        read_in_test(key)
    } else {
        read(key)
    };
    let stored = stored.unwrap_or_else(|reason| {
        tell(SecretNotRead, key, &reason);
        None
    });
    let key = key.to_owned();
    unowned(|| {
        let value = signal(stored);
        let is_first = SECRETS.with_borrow_mut(|secrets| {
            let is_first = !secrets.keys().any(|(_, launch)| *launch == place.1);
            secrets.insert(place, value);
            is_first
        });
        if is_first {
            try_again_when_hidden();
        }
        let mut is_mounting = true;
        effect(move || {
            let value = value.get();
            if !std::mem::take(&mut is_mounting) {
                keep(&key, value);
            }
        });
        value
    })
}

fn of_launch(place: &(String, u32)) -> Option<Signal<Option<String>>> {
    SECRETS.with_borrow(|secrets| secrets.get(place).copied())
}

fn keep(key: &str, value: Option<String>) {
    if Headless::is_running() {
        note(SecretNotKept, key, keep_in_test(key, value));
    } else {
        VAULT.keep(key.to_owned(), value);
    }
}

fn try_again_when_hidden() {
    effect(|| {
        if app_state() != AppState::Hidden {
            return;
        }
        for key in known(SecretNotKept) {
            if let Some(value) = of_launch(&(key.clone(), launch_number())) {
                keep(&key, value.get_untracked());
            }
        }
    });
}

// The tape of an app only has whether there was one, and what is played gets another in its place.
fn read(key: &str) -> Result<Option<String>, String> {
    let stored = if is_played() {
        Ok(None)
    } else {
        store::read_secret(key)
    };
    let is_there = fact(
        || format!("there is a secret for {key}"),
        || matches!(stored, Ok(Some(_))),
    );
    stored.map(|stored| stored.or_else(|| is_there.then(|| "private".into())))
}

fn file_of_test() -> PathBuf {
    data_directory().join("secrets.json")
}

fn secrets_of_test() -> BTreeMap<String, String> {
    let json = fs::read(file_of_test()).unwrap_or_default();
    serde_json::from_slice(&json).unwrap_or_default()
}

fn read_in_test(key: &str) -> Result<Option<String>, String> {
    test_phone::storage_answers().map(|()| secrets_of_test().remove(key))
}

fn keep_in_test(key: &str, value: Option<String>) -> Kept {
    test_phone::storage_answers()?;
    let mut secrets = secrets_of_test();
    secrets.remove(key);
    secrets.extend(value.map(|value| (key.to_owned(), value)));
    let json = serde_json::to_vec(&secrets).expect("texts are written as JSON");
    fs::write(file_of_test(), json).expect("the folder of a test can be written in");
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Vault {
    fn keep(&'static self, key: String, value: Option<String>) {
        lock(&self.pending).insert(key, value);
        let write = async {
            for (key, kept) in background(|| self.write_pending(store::write_secret)).await {
                note(SecretNotKept, &key, kept);
            }
        };
        unowned(|| spawn(write));
    }

    fn write_pending(&self, write: impl Fn(&str, Option<&str>) -> Kept) -> Vec<(String, Kept)> {
        let _writing = lock(&self.writing);
        let pending = std::mem::take(&mut *lock(&self.pending));
        let written = pending.into_iter().map(|(key, value)| {
            let kept = write(&key, value.as_deref());
            (key, kept)
        });
        written.collect()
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
            value.map(drop).ok_or("the keychain is not there".into())
        };
        let told = [("pin", Ok(())), ("token", Err("the keychain is not there"))];
        let told = told.map(|(key, kept)| (key.to_owned(), kept.map_err(String::from)));
        assert_eq!(vault.write_pending(write), told);
        assert_eq!(vault.write_pending(write), []);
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

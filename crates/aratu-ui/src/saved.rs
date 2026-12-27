//! Values that survive the system ending the app in the background.

use std::cell::RefCell;
use std::collections::HashMap;

use aratu_reactive::{Signal, signal};
use serde::Serialize;
use serde::de::DeserializeOwned;

#[cfg(feature = "hosted")]
use crate::apps::Kept;

const FORMAT_VERSION: u8 = 2;

struct SavedValue {
    key: String,
    is_alive: Box<dyn Fn() -> bool>,
    to_json: Box<dyn Fn() -> Vec<u8>>,
}

#[derive(Default)]
struct SavedValues {
    restored: HashMap<String, Vec<u8>>,
    values: Vec<SavedValue>,
}

thread_local! {
    static SAVED: RefCell<SavedValues> = RefCell::default();
}

/// A signal whose value is restored if the system ends the app while it is in the background, and
/// when the app is reloaded in development. If its type changed, it starts as `initial` again.
pub fn saved<T>(key: &str, initial: T) -> Signal<T>
where
    T: Serialize + DeserializeOwned + 'static,
{
    let value = signal(take_restored(key).unwrap_or(initial));
    keep(
        key,
        move || value.is_alive(),
        move || value.with_untracked(to_json),
    );
    value
}

pub(crate) fn take_restored<T: DeserializeOwned>(key: &str) -> Option<T> {
    let json = SAVED.with_borrow_mut(|saved| saved.restored.remove(key))?;
    serde_json::from_slice(&json).ok()
}

pub(crate) fn keep(
    key: &str,
    is_alive: impl Fn() -> bool + 'static,
    to_json: impl Fn() -> Vec<u8> + 'static,
) {
    SAVED.with_borrow_mut(|saved| {
        let is_current = |value: &SavedValue| value.key != key && (value.is_alive)();
        saved.values.retain(is_current);
        saved.values.push(SavedValue {
            key: key.to_owned(),
            is_alive: Box::new(is_alive),
            to_json: Box::new(to_json),
        });
    });
}

pub(crate) fn to_json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}

pub(crate) fn save() -> Vec<u8> {
    SAVED.with_borrow_mut(|saved| {
        saved.values.retain(|value| (value.is_alive)());
        let mut bytes = vec![FORMAT_VERSION];
        for value in &saved.values {
            for part in [value.key.as_bytes(), &(value.to_json)()] {
                bytes.extend(u32::try_from(part.len()).unwrap_or(u32::MAX).to_le_bytes());
                bytes.extend(part);
            }
        }
        bytes
    })
}

pub(crate) fn restore(bytes: &[u8]) {
    let Some(restored) = read(bytes) else { return };
    SAVED.with_borrow_mut(|saved| saved.restored = restored);
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&SAVED, SavedValues::default());
}

pub(crate) fn reset() {
    drop(SAVED.take());
}

fn read(bytes: &[u8]) -> Option<HashMap<String, Vec<u8>>> {
    let (&version, mut rest) = bytes.split_first()?;
    if version != FORMAT_VERSION {
        return None;
    }
    let mut next = || -> Option<Vec<u8>> {
        let (length, after) = rest.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
        let (part, after) = after.split_at_checked(length)?;
        rest = after;
        Some(part.to_vec())
    };
    let mut restored = HashMap::new();
    while let Some(key) = next() {
        restored.insert(String::from_utf8(key).ok()?, next()?);
    }
    Some(restored)
}

#[cfg(test)]
mod tests {
    use aratu_reactive::scope;
    use serde::Deserialize;

    use super::*;

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    enum Screen {
        Inbox,
        Message { index: usize },
    }

    fn forget() {
        SAVED.with_borrow_mut(|saved| *saved = SavedValues::default());
    }

    fn restart() {
        let bytes = save();
        forget();
        restore(&bytes);
    }

    #[test]
    fn values_are_restored_by_key() {
        forget();
        let (name, screen) = (saved("name", String::new()), saved("screen", Screen::Inbox));
        name.set("à maré 🦀".into());
        screen.set(Screen::Message { index: 7 });

        restart();
        let message = Screen::Message { index: 7 };
        assert_eq!(saved("screen", Screen::Inbox).get_untracked(), message);
        assert_eq!(saved("name", String::new()).get_untracked(), "à maré 🦀");
        assert_eq!(saved("other", 3).get_untracked(), 3);
    }

    #[test]
    fn a_value_is_restored_once() {
        forget();
        saved("count", 0).set(5);
        restart();
        assert_eq!(saved("count", 0).get_untracked(), 5);
        assert_eq!(saved("count", 0).get_untracked(), 0);
    }

    #[test]
    fn a_value_of_another_type_starts_again() {
        forget();
        saved("choice", String::from("blue"));
        restart();
        assert_eq!(saved("choice", 1).get_untracked(), 1);
    }

    #[test]
    fn a_disposed_signal_is_not_saved() {
        forget();
        let (screen, _) = scope(|| saved("closed", 1));
        saved("open", 2).set(3);
        screen.dispose();
        let restored = read(&save()).expect("saved values");
        assert_eq!(restored, HashMap::from([("open".into(), b"3".to_vec())]));
    }

    #[test]
    fn the_last_signal_with_a_key_is_the_one_saved() {
        forget();
        saved("field", 0).set(1);
        saved("field", 0).set(2);
        let restored = read(&save()).expect("saved values");
        assert_eq!(restored, HashMap::from([("field".into(), b"2".to_vec())]));
    }

    #[test]
    fn damaged_bytes_restore_what_can_be_read() {
        forget();
        let (name, count) = (saved("name", String::from("crab")), saved("count", 7));
        let bytes = save();
        forget();
        aratu_damage::read_damaged(&bytes, |copy| {
            restore(copy);
            saved("name", String::new());
            saved("count", 0);
        });
        assert!(name.is_alive() && count.is_alive());
    }

    #[test]
    fn invalid_bytes_restore_nothing() {
        forget();
        for bytes in [&[][..], &[9, 1, 2], &[FORMAT_VERSION, 200, 0, 0, 0, b'a']] {
            restore(bytes);
            assert_eq!(saved("name", 4).get_untracked(), 4);
        }
    }
}

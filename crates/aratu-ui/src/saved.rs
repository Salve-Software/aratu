//! Text that survives the system ending the app in the background.

use std::cell::RefCell;
use std::collections::HashMap;

use aratu_reactive::{Signal, signal};

const FORMAT_VERSION: u8 = 1;

#[derive(Default)]
struct SavedTexts {
    restored: HashMap<String, String>,
    signals: Vec<(String, Signal<String>)>,
}

thread_local! {
    static SAVED: RefCell<SavedTexts> = RefCell::default();
}

/// A signal whose text is restored if the system ends the app while it is in the background.
pub fn saved(key: &str, initial: impl Into<String>) -> Signal<String> {
    let given = SAVED.with_borrow_mut(|kept| kept.restored.remove(key));
    let text = signal(given.unwrap_or_else(|| initial.into()));
    SAVED.with_borrow_mut(|kept| {
        kept.signals
            .retain(|(old, text)| old != key && text.is_alive());
        kept.signals.push((key.to_owned(), text));
    });
    text
}

pub(crate) fn save() -> Vec<u8> {
    SAVED.with_borrow_mut(|kept| {
        kept.signals.retain(|(_, text)| text.is_alive());
        let mut bytes = vec![FORMAT_VERSION];
        for (key, text) in &kept.signals {
            for part in [key.as_bytes(), text.get_untracked().as_bytes()] {
                bytes.extend(u32::try_from(part.len()).unwrap_or(u32::MAX).to_le_bytes());
                bytes.extend(part);
            }
        }
        bytes
    })
}

pub(crate) fn restore(bytes: &[u8]) {
    let Some(restored) = read(bytes) else { return };
    SAVED.with_borrow_mut(|kept| kept.restored = restored);
}

fn read(bytes: &[u8]) -> Option<HashMap<String, String>> {
    let (&layout, mut rest) = bytes.split_first()?;
    if layout != FORMAT_VERSION {
        return None;
    }
    let mut next = || -> Option<String> {
        let (length, after) = rest.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
        let (text, after) = after.split_at_checked(length)?;
        rest = after;
        String::from_utf8(text.to_vec()).ok()
    };
    let mut restored = HashMap::new();
    while let Some(key) = next() {
        restored.insert(key, next()?);
    }
    Some(restored)
}

#[cfg(test)]
mod tests {
    use aratu_reactive::scope;

    use super::*;

    fn forget() {
        SAVED.with_borrow_mut(|kept| *kept = SavedTexts::default());
    }

    #[test]
    fn what_is_saved_is_given_back_under_its_key() {
        forget();
        let (name, note) = (saved("name", ""), saved("note", "first"));
        name.set("Ana Ribeiro".into());
        note.set("à maré 🦀".into());
        let bytes = save();

        forget();
        restore(&bytes);
        assert_eq!(saved("note", "first").get_untracked(), "à maré 🦀");
        assert_eq!(saved("name", "").get_untracked(), "Ana Ribeiro");
        assert_eq!(saved("other", "new").get_untracked(), "new");
    }

    #[test]
    fn a_text_whose_screen_is_gone_is_not_saved() {
        forget();
        let (screen, _) = scope(|| saved("gone", "x"));
        let stays = saved("stays", "y");
        screen.dispose();
        stays.set("z".into());
        forget_restored_and(save(), |restored| {
            assert_eq!(restored.get("stays").map(String::as_str), Some("z"));
            assert!(!restored.contains_key("gone"));
        });
    }

    #[test]
    fn a_key_asked_for_again_keeps_the_last_text() {
        forget();
        saved("field", "a").set("first".into());
        saved("field", "b").set("second".into());
        forget_restored_and(save(), |restored| {
            assert_eq!(restored.len(), 1);
            assert_eq!(restored["field"], "second");
        });
    }

    #[test]
    fn bytes_that_are_not_what_was_saved_change_nothing() {
        forget();
        for bytes in [&[][..], &[9, 1, 2], &[FORMAT_VERSION, 200, 0, 0, 0, b'a']] {
            restore(bytes);
            assert_eq!(saved("name", "kept").get_untracked(), "kept");
        }
    }

    fn forget_restored_and(bytes: Vec<u8>, check: impl FnOnce(&HashMap<String, String>)) {
        check(&read(&bytes).expect("what was saved"));
    }
}

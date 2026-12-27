//! Mistakes in the code of an app, as the framework notices them in development.

use std::cell::RefCell;
use std::panic::Location;

use crate::runtime::once;

/// Something in the code of an app that does not do what it looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mistake {
    ReadOnce,
    SameKey,
    DeadButton,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warning {
    pub mistake: Mistake,
    pub place: Option<&'static Location<'static>>,
}

thread_local! {
    static KEPT: RefCell<Option<Vec<Warning>>> = const { RefCell::new(None) };
}

impl Mistake {
    pub fn problem(self) -> &'static str {
        match self {
            Self::ReadOnce => {
                "a signal was read here once, as the screen was described, and has changed since. \
                 What was made of it is old"
            }
            Self::SameKey => {
                "two items of the `each` or the `list_of` that is made here have the same key, and \
                 are taken for one"
            }
            Self::DeadButton => "the button that is made here does nothing when it is tapped",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Self::ReadOnce => {
                "give the signal itself, `text(count)`, the function itself, \
                 `background(theme::surface)`, or a closure that reads it, \
                 `text(move || format!(\"{} left\", count.get()))`. What is meant to be read once is \
                 read with `get_untracked`"
            }
            Self::SameKey => "a key is what an item has for itself, such as its `id`",
            Self::DeadButton => {
                "give it an `on_tap`, or `disabled(true)` while there is nothing to do"
            }
        }
    }
}

/// Tells a mistake on the terminal, or to `take_warnings` if this thread called it before.
pub fn warn(warning: Warning) {
    let is_kept = KEPT.with_borrow_mut(|kept| {
        let kept = kept.as_mut();
        kept.map(|kept| kept.push(warning)).is_some()
    });
    if !is_kept {
        let Warning { mistake, place } = warning;
        let place = place.map_or_else(String::new, |place| format!("{place}: "));
        eprintln!("{place}{}: {}", mistake.problem(), mistake.help());
    }
}

/// Returns the warnings of this thread since the last call. From the first one on they are kept for the
/// next, and not on the terminal.
pub fn take_warnings() -> Vec<Warning> {
    once::forget_told();
    KEPT.replace(Some(Vec::new())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_asks_for_the_warnings_gets_them_once() {
        let warning = |mistake| Warning {
            mistake,
            place: None,
        };
        warn(warning(Mistake::ReadOnce));
        assert!(take_warnings().is_empty(), "nobody had asked");
        warn(warning(Mistake::SameKey));
        assert_eq!(take_warnings(), [warning(Mistake::SameKey)]);
        assert!(take_warnings().is_empty());
    }
}

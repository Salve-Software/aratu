//! Rows that come or are given another item as a list is scrolled. What is in them is there at once.

use aratu_reactive::{Scope, Signal};

use super::{Host, read, with};

pub(super) struct Renewed {
    pub(super) node: usize,
    pub(super) scope: Scope,
}

impl Host {
    pub(super) fn is_of_another_item(&self, node: usize) -> bool {
        let renewed = &self.lists.renewed;
        let is_renewed = |node: usize| renewed.iter().any(|row| row.node == node);
        !renewed.is_empty() && self.ancestors(Some(node)).any(is_renewed)
    }
}

// Returns what `build` does, with `comes_by_scrolling` true in it.
pub(super) fn coming_by_scrolling<R>(build: impl FnOnce() -> R) -> R {
    with(|host| host.lists.is_scrolled_to = true);
    let row = build();
    with(|host| host.lists.is_scrolled_to = false);
    row
}

/// Whether what is described now is in a row that comes as its list is scrolled, and not with the list.
#[doc(hidden)]
pub fn comes_by_scrolling() -> bool {
    read(|host| host.lists.is_scrolled_to)
}

/// Whether a signal was made in a row that is given another item in this frame. What follows the item
/// is there at once then.
#[doc(hidden)]
pub fn is_of_another_item(signal: Signal<f32>) -> bool {
    read(|host| host.lists.renewed.iter().any(|row| row.scope.holds(signal)))
}

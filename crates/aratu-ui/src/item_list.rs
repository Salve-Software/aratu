//! Lists of items, whose rows get the item that they show.

use std::hash::{BuildHasher, Hash};
use std::rc::Rc;

use aratu_reactive::{Memo, Mistake, Signal, effect, memo, signal, untrack};
use rustc_hash::{FxBuildHasher, FxHashSet};

use crate::element::props::{Fixed, FromSignal, Reactive};
use crate::element::source::Source;
use crate::{Element, measured_list};

// Of a row with two lines of text. The rows are measured as they come near.
const USUAL_HEIGHT: f32 = 64.0;

/// The items of a list: a signal or a memo of a `Vec`, a closure that returns one, or one that never
/// changes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a `Vec<{T}>`, nor a signal, a memo or a closure that gives one",
    label = "this takes a `Vec` or what gives one",
    note = "a signal of a list is given as it is: `list_of(books, |book| book.id, book_row)`",
    note = "the type of the items is `#[derive(Clone, PartialEq)]`"
)]
pub trait IntoItems<T, Kind> {
    #[doc(hidden)]
    fn into_items(self) -> Items<T>;

    #[doc(hidden)]
    fn into_item_reader(self) -> impl Fn() -> Vec<T> + 'static;
}

#[doc(hidden)]
pub enum Items<T> {
    Signal(Signal<Vec<T>>),
    Memo(Memo<Vec<T>>),
}

impl<T> Clone for Items<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Items<T> {}

impl<T: 'static> Items<T> {
    #[doc(hidden)]
    pub fn with<R>(self, f: impl FnOnce(&Vec<T>) -> R) -> R {
        match self {
            Self::Signal(items) => items.with(f),
            Self::Memo(items) => items.with(f),
        }
    }
}

impl<T: Clone + 'static> IntoItems<T, Fixed> for Vec<T> {
    fn into_items(self) -> Items<T> {
        Items::Signal(signal(self))
    }

    fn into_item_reader(self) -> impl Fn() -> Self + 'static {
        move || self.clone()
    }
}

impl<T: Clone + 'static> IntoItems<T, FromSignal> for Signal<Vec<T>> {
    fn into_items(self) -> Items<T> {
        Items::Signal(self)
    }

    fn into_item_reader(self) -> impl Fn() -> Vec<T> + 'static {
        move || self.get()
    }
}

impl<T: Clone + 'static> IntoItems<T, FromSignal> for Memo<Vec<T>> {
    fn into_items(self) -> Items<T> {
        Items::Memo(self)
    }

    fn into_item_reader(self) -> impl Fn() -> Vec<T> + 'static {
        move || self.get()
    }
}

impl<T: PartialEq + 'static, F: Fn() -> Vec<T> + 'static> IntoItems<T, Reactive> for F {
    fn into_items(self) -> Items<T> {
        Items::Memo(memo(self))
    }

    fn into_item_reader(self) -> impl Fn() -> Vec<T> + 'static {
        self
    }
}

/// A list with a row for each item, of which only those near the visible area are mounted. The key is
/// what an item has for itself, such as its `id`. A row gets a signal of its item, as in `each`.
#[track_caller]
pub fn list_of<T: Clone + PartialEq + 'static, K: Hash, Kind>(
    items: impl IntoItems<T, Kind>,
    key: impl Fn(&T) -> K + 'static,
    row: impl Fn(Signal<T>) -> Element + 'static,
) -> Element {
    let items = items.into_items();
    let row_at = move |index: Signal<usize>| {
        let shown = move || items.with(|items| items[index.get()].clone());
        let item = signal(untrack(shown));
        effect(move || item.set(shown()));
        row(item)
    };
    let key_at = move |index| items.with(|items| FxBuildHasher.hash_one(key(&items[index])));
    let key_at = Rc::new(key_at);
    if cfg!(debug_assertions) {
        tell_of_twins(items, Rc::clone(&key_at), Source::of_caller());
    }
    let list = measured_list(move || items.with(Vec::len), USUAL_HEIGHT, row_at);
    list.with_rows("keys", |rows| {
        rows.keys = Some(key_at);
        rows.keep_items = true;
    })
}

fn tell_of_twins<T: 'static>(
    items: Items<T>,
    key_at: Rc<impl Fn(usize) -> u64 + 'static>,
    source: Source,
) {
    effect(move || {
        let mut seen = FxHashSet::default();
        let mut indices = 0..items.with(Vec::len);
        if !indices.all(|index| seen.insert(key_at(index))) {
            source.tell(Mistake::SameKey);
        }
    });
}

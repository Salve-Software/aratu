//! The items, kept on the disk.

use aratu::Signal;
use aratu::system::persisted;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Item {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) count: u32,
    pub(crate) is_bought: bool,
}

pub(crate) fn items() -> Signal<Vec<Item>> {
    persisted("items", Vec::new())
}

pub(crate) fn hides_bought() -> Signal<bool> {
    persisted("hides_bought", false)
}

pub(crate) fn find(id: u64) -> Option<Item> {
    items().with_untracked(|items| items.iter().find(|item| item.id == id).cloned())
}

pub(crate) fn add(name: &str) {
    items().update(|items| {
        let last = items.iter().map(|item| item.id).max();
        items.push(Item {
            id: last.unwrap_or(0) + 1,
            name: name.into(),
            count: 1,
            is_bought: false,
        });
    });
}

pub(crate) fn edit(id: u64, change: impl FnOnce(&mut Item)) {
    items().update(|items| {
        if let Some(item) = items.iter_mut().find(|item| item.id == id) {
            change(item);
        }
    });
}

pub(crate) fn remove(id: u64) {
    items().update(|items| items.retain(|item| item.id != id));
}

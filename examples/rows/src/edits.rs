//! The list of the benchmark, and the edits to it.

use aratu_reactive::{Scope, scope};
use aratu_ui::{Signal, batch, signal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    Create,
    Update,
    Swap,
    Remove,
    Append,
    Replace,
    Clear,
}

impl Edit {
    pub(crate) const ALL: [Self; 7] = [
        Self::Create,
        Self::Update,
        Self::Swap,
        Self::Remove,
        Self::Append,
        Self::Replace,
        Self::Clear,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Swap => "swap",
            Self::Remove => "remove",
            Self::Append => "append",
            Self::Replace => "replace",
            Self::Clear => "clear",
        }
    }
}

#[derive(Clone)]
pub(crate) struct Item {
    pub(crate) id: u32,
    pub(crate) label: Signal<String>,
    scope: Scope,
}

impl PartialEq for Item {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.label == other.label
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Items {
    list: Signal<Vec<Item>>,
    next_id: Signal<u32>,
}

impl Items {
    pub(crate) fn new() -> Self {
        Self {
            list: signal(Vec::new()),
            next_id: signal(0),
        }
    }

    pub(crate) fn list(self) -> Signal<Vec<Item>> {
        self.list
    }

    fn create(self, count: u32) -> Vec<Item> {
        let first = self.next_id.get_untracked();
        self.next_id.set(first + count);
        (first..first + count)
            .map(|id| {
                let (scope, label) = scope(|| signal(format!("row number {id}")));
                Item { id, label, scope }
            })
            .collect()
    }

    fn replace(self, mut items: Vec<Item>) {
        self.list.update(|list| std::mem::swap(list, &mut items));
        for item in items {
            item.scope.dispose();
        }
    }

    pub(crate) fn apply(self, edit: Edit, rows: u32) {
        match edit {
            Edit::Create | Edit::Replace => self.replace(self.create(rows)),
            Edit::Clear => self.replace(Vec::new()),
            Edit::Append => {
                let items = self.create(rows);
                self.list.update(|list| list.extend(items));
            }
            Edit::Update => batch(|| {
                for item in self.list.get().iter().step_by(10) {
                    item.label.update(|label| label.push_str(" !"));
                }
            }),
            Edit::Swap => self.list.update(|list| {
                let last = list.len().saturating_sub(2);
                if last > 1 {
                    list.swap(1, last);
                }
            }),
            Edit::Remove => self.list.update(|list| {
                if !list.is_empty() {
                    list.remove(list.len() / 2).scope.dispose();
                }
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels_alive(items: &[Item]) -> Vec<bool> {
        items.iter().map(|item| item.label.is_alive()).collect()
    }

    #[test]
    fn removing_a_row_frees_only_its_label() {
        let items = Items::new();
        items.apply(Edit::Create, 3);
        let before = items.list.get();
        items.apply(Edit::Remove, 3);
        assert_eq!(labels_alive(&before), [true, false, true]);
    }

    #[test]
    fn replacing_the_rows_frees_all_the_old_labels() {
        let items = Items::new();
        items.apply(Edit::Create, 2);
        let before = items.list.get();
        items.apply(Edit::Replace, 2);
        assert_eq!(labels_alive(&before), [false, false]);
        assert_eq!(labels_alive(&items.list.get()), [true, true]);
    }
}

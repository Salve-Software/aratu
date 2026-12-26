//! Fields that are checked together.

use aratu_ui::{Memo, Signal, on_cleanup, signal, untrack};

/// The fields that one button sends or saves. Each has a `check`.
#[derive(Clone, Copy)]
pub struct Form {
    fields: Signal<Vec<Checked>>,
}

#[derive(Clone, Copy)]
pub(crate) struct Checked {
    pub(crate) problem: Memo<Option<String>>,
    pub(crate) is_told: Signal<bool>,
    pub(crate) is_focused: Signal<bool>,
}

impl Checked {
    pub(crate) fn told(self) -> Option<String> {
        if self.is_told.get() {
            self.problem.get()
        } else {
            None
        }
    }
}

/// Makes a `Form`, to give to the `check` of its fields.
pub fn form() -> Form {
    Form {
        fields: signal(Vec::new()),
    }
}

impl Form {
    /// Returns whether nothing is wrong. Otherwise each field tells what is, and the first one that
    /// is wrong is written in.
    pub fn check(self) -> bool {
        let fields = self.fields.get_untracked();
        for field in &fields {
            field.is_told.set(true);
        }
        let is_wrong = |field: &&Checked| untrack(|| field.problem.with(Option::is_some));
        let first = fields.iter().find(is_wrong);
        if let Some(first) = first {
            first.is_focused.set(true);
        }
        first.is_none()
    }

    pub(crate) fn add(self, field: Checked) {
        self.fields.update(|fields| fields.push(field));
        on_cleanup(move || {
            let is_other = |other: &Checked| other.is_told != field.is_told;
            self.fields.update(|fields| fields.retain(is_other));
        });
    }
}

//! The row over the keys that offers passwords. As a field for one gets the keyboard, UIKit tells of the keys
//! alone, and of the row a moment later. What is over the keyboard goes at once to where the row will be.

use std::cell::Cell;
use std::time::Duration;

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::DefinedClass;
use objc2_core_foundation::CGFloat;

use super::keyboard::keyboard_moves;
use super::view::AratuView;
use super::{FieldTraits, VIEW};
use crate::host::turns::AppId;

const COMES_WITHIN: Duration = Duration::from_secs(1);
const NEVER_SEEN: CGFloat = 60.0;

#[derive(Clone, Copy)]
pub(super) enum RowOf {
    SavedAccount,
    NewAccount,
    Secret,
}

pub(super) struct KeyboardRow {
    awaited: Cell<Option<RowOf>>,
    is_late: Cell<bool>,
    last_heights: [Cell<CGFloat>; 3],
    keys: Cell<CGFloat>,
    wait: Cell<u32>,
}

impl Default for KeyboardRow {
    fn default() -> Self {
        Self {
            awaited: Cell::new(None),
            is_late: Cell::new(false),
            last_heights: [NEVER_SEEN, 0.0, 0.0].map(Cell::new),
            keys: Cell::new(CGFloat::INFINITY),
            wait: Cell::new(0),
        }
    }
}

impl KeyboardRow {
    fn begin_wait(&self) -> u32 {
        let wait = self.wait.get().wrapping_add(1);
        self.wait.set(wait);
        wait
    }
}

impl RowOf {
    pub(super) fn field(kind: FieldTraits, is_beside_new_password: bool) -> Option<Self> {
        match kind.content {
            Some("username") if is_beside_new_password => Some(Self::NewAccount),
            Some("username" | "password") => Some(Self::SavedAccount),
            None if kind.secure => Some(Self::Secret),
            _ => None,
        }
    }
}

impl AratuView {
    pub(super) fn await_row(&self, of: Option<RowOf>) {
        let row = &self.ivars().row;
        row.awaited.set(of);
        row.is_late.set(false);
        row.keys.set(CGFloat::INFINITY);
        row.begin_wait();
    }

    pub(super) fn with_row_to_come(&self, covered: CGFloat) -> CGFloat {
        let row = &self.ivars().row;
        let now = self.bottom_inset();
        let is_lower = covered < now && covered > self.safe_area().bottom;
        let is_kept_free = is_lower && !row.is_late.get();
        match row.awaited.get().filter(|_| is_kept_free) {
            Some(of) => now.min(covered + row.last_heights[of as usize].get()),
            None => covered,
        }
    }

    pub(super) fn keyboard_told(&self, covered: CGFloat) {
        let row = &self.ivars().row;
        let Some(of) = row.awaited.get() else {
            return;
        };
        let height = covered - row.keys.replace(covered);
        if height > 0.0 {
            row.last_heights[of as usize].set(height);
            return self.await_row(None);
        }
        if row.is_late.get() {
            return;
        }
        let wait = row.begin_wait();
        let go_on = move || {
            let view = VIEW.with_borrow(Clone::clone);
            view.inspect(|view| view.go_on_without_row(wait));
        };
        let when = DispatchTime::try_from(COMES_WITHIN).unwrap_or(DispatchTime::NOW);
        let app = AppId::current();
        let _ = DispatchQueue::main().after(when, move || app.run_soon(go_on));
    }

    fn go_on_without_row(&self, wait: u32) {
        let row = &self.ivars().row;
        let is_last = row.wait.get() == wait;
        if let Some(of) = row.awaited.get().filter(|_| is_last) {
            let is_room_empty = self.bottom_inset() > row.keys.get();
            if is_room_empty {
                row.last_heights[of as usize].set(0.0);
            }
            row.is_late.set(true);
            keyboard_moves(0.0);
        }
    }
}

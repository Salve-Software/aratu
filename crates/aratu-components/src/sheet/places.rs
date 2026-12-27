//! What the places of open sheets go by. It is how far a sheet is hidden, but for a user who asked for
//! less motion: a sheet fades in its place then, and only a finger moves it.

use std::cell::Cell;
use std::rc::Rc;

use aratu_ui::{Signal, effect, memo, on_cleanup, signal};

use super::rise::Rise;

pub(super) struct Places {
    away: Cell<Signal<f32>>,
    not_covering: Cell<Signal<f32>>,
    still: Cell<Option<Signal<f32>>>,
}

impl Places {
    pub(super) fn by(hidden: Signal<f32>) -> Self {
        Self {
            away: Cell::new(hidden),
            not_covering: Cell::new(hidden),
            still: Cell::new(None),
        }
    }

    pub(super) fn away(&self) -> f32 {
        self.away.get().get()
    }

    // For the sheets under it, which make room for it.
    pub(super) fn not_covering(&self) -> f32 {
        self.not_covering.get().get()
    }

    pub(super) fn are_still(&self) -> bool {
        self.still.get().is_some()
    }

    fn go_by(&self, signal: Signal<f32>) {
        let before = self.away.replace(signal);
        if before != signal {
            before.update(|_| ());
        }
    }
}

impl Rise {
    // Until it is closed. The sheets under it are as they are behind it once it hides them.
    pub(super) fn stand_still(self: &Rc<Self>) {
        let (hidden, is_open) = (self.hidden, self.is_open);
        let (still, not_covering) = (signal(0.0), signal(1.0));
        self.places.still.set(Some(still));
        self.places.away.set(still);
        self.places.not_covering.set(not_covering);
        let is_whole = memo(move || hidden.get() == 0.0);
        effect(move || match (is_open.get(), is_whole.get()) {
            (true, true) => not_covering.set(0.0),
            (true, false) => {}
            (false, _) => not_covering.set(1.0),
        });
        let rise = Rc::clone(self);
        on_cleanup(move || {
            rise.places.still.set(None);
            rise.places.away.set(rise.hidden);
            rise.places.not_covering.set(rise.hidden);
        });
    }

    pub(super) fn faded(&self) -> f32 {
        let hidden = self.hidden.get();
        if self.places.away.get() == self.hidden {
            1.0
        } else {
            (1.0 - hidden).clamp(0.0, 1.0)
        }
    }

    pub(super) fn fade_from_rest(&self) {
        let is_at_rest = self.hidden.get_untracked().fract() == 0.0;
        if let Some(still) = self.places.still.get().filter(|_| is_at_rest) {
            self.places.go_by(still);
        }
    }

    pub(super) fn be_moved(&self) {
        if self.places.away.get() != self.hidden {
            self.hidden.set(0.0);
            self.places.go_by(self.hidden);
        }
    }
}

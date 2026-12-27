//! Which panes have to be placed again, so that the others cost nothing: those that were asked for, as
//! by a scroll, a pose or the layout, and those that show in one that moved. What is drawn of the texts
//! and images of a pane is looked at again if it was asked for, or if the one around is redrawn.

use super::Panes;
use crate::host::{Host, compact};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Marks(u8);

impl Marks {
    const NONE: Self = Self(0);
    pub(crate) const ASKED: Self = Self(1);
    pub(crate) const MOVED: Self = Self(1 << 1);
    pub(crate) const REDRAWN: Self = Self(1 << 2);
    pub(crate) const NEEDED: Self = Self(1 << 3);

    pub(crate) fn has(self, mark: Self) -> bool {
        self.0 & mark.0 != 0
    }

    pub(crate) fn add(&mut self, mark: Self) {
        self.0 |= mark.0;
    }
}

// The marks of the panes that are placed now, and of those that were asked for since that began.
#[derive(Default)]
pub(crate) struct PaneMarks {
    asked: Vec<Marks>,
    now: Vec<Marks>,
}

impl PaneMarks {
    pub(super) fn add_new(&mut self, pane: usize) {
        if pane == self.asked.len() {
            self.asked.push(Marks::NONE);
            self.now.push(Marks::NONE);
        }
        self.ask_for_all_in(pane);
    }

    pub(super) fn truncate(&mut self, end: usize) {
        compact::truncate(&mut self.asked, end);
        compact::truncate(&mut self.now, end);
    }

    pub(crate) fn ask(&mut self, pane: usize) {
        self.asked[pane].add(Marks::ASKED);
    }

    pub(crate) fn ask_for_all_in(&mut self, pane: usize) {
        self.asked[pane].add(Marks::ASKED);
        self.asked[pane].add(Marks::MOVED);
    }

    pub(super) fn need(&mut self, pane: usize) -> bool {
        let is_new = !self.asked[pane].has(Marks::NEEDED);
        self.asked[pane].add(Marks::ASKED);
        self.asked[pane].add(Marks::NEEDED);
        is_new
    }

    pub(crate) fn is_needed(&self, pane: usize) -> bool {
        self.asked[pane].has(Marks::NEEDED)
    }

    pub(crate) fn begin(&mut self) {
        std::mem::swap(&mut self.asked, &mut self.now);
    }

    pub(crate) fn end(&mut self) {
        self.now.fill(Marks::NONE);
    }

    pub(crate) fn forget_asked(&mut self) {
        self.asked.fill(Marks::NONE);
    }

    // For panes that were resolved and whose layers were not placed.
    pub(crate) fn ask_for_all_in_those_asked(&mut self) {
        for marks in self
            .asked
            .iter_mut()
            .filter(|marks| marks.has(Marks::ASKED))
        {
            marks.add(Marks::MOVED);
        }
    }

    pub(crate) fn now(&self, pane: usize) -> Marks {
        self.now[pane]
    }

    pub(crate) fn mark_now(&mut self, pane: usize, mark: Marks) {
        self.now[pane].add(mark);
    }
}

impl Panes {
    pub(crate) fn goes_along(&self, pane: usize) -> bool {
        self.marks.now(self[pane].parent).has(Marks::MOVED)
    }
}

impl Host {
    pub(crate) fn place_again(&mut self, pane: usize) {
        self.panes.marks.ask(pane);
        self.pending.scroll = true;
    }

    pub(crate) fn place_again_if(&mut self, pane: usize, has_moved: bool) -> bool {
        if has_moved {
            self.place_again(pane);
        }
        has_moved
    }

    pub(crate) fn place_all_in(&mut self, pane: usize) {
        self.panes.marks.ask_for_all_in(pane);
        self.pending.scroll = true;
    }

    pub(crate) fn place_every_pane(&mut self) {
        self.place_all_in(0);
    }
}

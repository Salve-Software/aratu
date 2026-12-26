//! When a flush has nothing to do: nothing used the host since the last one, and nothing is due.

use std::time::Instant;

use super::{Host, read};
use crate::clock;

#[derive(Default)]
pub(super) struct Rest {
    pub(super) holds: bool,
    pub(super) has_work: bool,
    pub(super) until: Option<Instant>,
    is_calm: bool,
}

impl Rest {
    // An app that answers each flush with another change would have frames without an end.
    pub(super) fn give_up(&mut self) {
        (self.has_work, self.is_calm) = (false, true);
    }
}

impl Host {
    pub(super) fn rests(&self, view: (f32, f32, f32)) -> bool {
        let is_early = |until| clock::now() < until;
        let holds = self.rest.holds && self.rest.is_calm && self.view == view;
        holds && self.rest.until.is_none_or(is_early)
    }

    pub(super) fn come_to_rest(&mut self, now: Instant, next_fade: Option<Instant>) {
        let dues = [
            next_fade,
            self.next_blink(now),
            self.compact_due(),
            self.next_release(),
        ];
        let has_work = self.has_work_left();
        self.rest = Rest {
            holds: true,
            has_work,
            until: dues.into_iter().flatten().min(),
            is_calm: !has_work && !self.is_moving(),
        };
    }

    // What code of the app changed as the flush ended, and what comes a little in each.
    fn has_work_left(&self) -> bool {
        let pending = &self.pending;
        let has_to_move = pending.layout || pending.scroll || pending.lifted || pending.regions;
        has_to_move
            || !pending.unculled.is_empty()
            || self.edits.are_pending()
            || self.exits.are_pending()
            || self.look.is_behind
    }

    fn is_moving(&self) -> bool {
        let has_glides = !self.motions.glides.is_empty();
        has_glides || self.motions.sharpen_at.is_some() || self.pictures.are_awaited()
    }
}

pub(crate) fn has_work_left() -> bool {
    read(|host| host.rest.has_work)
}

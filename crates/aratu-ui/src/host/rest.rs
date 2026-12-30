//! When a flush has nothing to do: nothing used the host since the last one, and nothing is due. What
//! uses it between the calls of the shell, as an event of a native view does, wakes the app.

use std::time::Instant;

use aratu_shell::Waker;

use super::{Host, keeping_rest, read, with};
use crate::clock;

#[derive(Default)]
pub(super) struct Rest {
    pub(super) holds: bool,
    pub(super) has_work: bool,
    pub(super) until: Option<Instant>,
    is_calm: bool,
    pub(super) is_between_calls: bool,
}

impl Host {
    // An app that answers each flush with another change would have frames without an end. What is on
    // its way needs the next flush all the same.
    pub(super) fn give_up(&mut self) {
        (self.rest.has_work, self.rest.is_calm) = (false, !self.is_moving());
    }

    #[cold]
    #[inline(never)]
    pub(super) fn end_rest(&mut self) {
        self.rest.holds = false;
        if self.rest.is_between_calls
            && let Some(waker) = &self.waker
        {
            waker.wake();
        }
    }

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
            ..self.rest
        };
        if self.pictures.has_any_that_moves() {
            let next_frame = self.pictures.next_frame_due();
            self.rest.until = self.rest.until.into_iter().chain(next_frame).min();
        }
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

pub(crate) fn is_calm() -> bool {
    read(|host| host.rest.is_calm)
}

pub(crate) fn edited_at() -> Option<Instant> {
    read(|host| host.editing_field().map(|_| host.fields.blink_from))
}

pub(crate) fn begin_call() {
    keeping_rest(|host| host.rest.is_between_calls = false);
}

pub(crate) fn set_waker(waker: Waker) {
    with(|host| host.waker = Some(waker));
}

pub(crate) fn forget_waker() {
    with(|host| host.waker = None);
}

pub(crate) fn note_change() {
    with(|_| ());
}

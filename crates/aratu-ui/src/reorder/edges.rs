//! What scrolls while a row is held near an edge: its list, and what the list is in.

use std::cell::Cell;
use std::time::{Duration, Instant};

use aratu_layout::Axis;
use aratu_reactive::{Signal, signal};

use super::carrier::Hover;
use crate::animation::{repeat, stop_animation};
use crate::clock;
use crate::host::gestures::drags::flick_to_next_stop;
use crate::host::nodes::NodeRef;
use crate::host::scrollers_around::{scroll_content, scrollers_around};
use crate::host::sight::is_coasting;

const EDGE: f32 = 56.0;
const FASTEST: f32 = 900.0;
const FASTEST_AROUND: f32 = 600.0;
const LONGEST_STEP: f32 = 0.05;
const WAY_BEFORE_IT_SCROLLS: f32 = 8.0;
const UNTIL_A_PAGE_TURNS: Duration = Duration::from_millis(400);
const BETWEEN_PAGES: Duration = Duration::from_millis(900);

#[derive(Clone, Copy)]
struct Pull {
    scroller: NodeRef,
    axis: Axis,
    part_of_fastest: f32,
    has_stops: bool,
}

pub(super) struct Edges {
    ticks: Signal<f32>,
    last: Cell<Option<Instant>>,
    has_left: Cell<[[bool; 2]; 2]>,
    page_due: Cell<Option<Instant>>,
    is_turning: Cell<bool>,
}

impl Edges {
    pub(super) fn new() -> Self {
        Self {
            ticks: signal(0.0),
            last: Cell::new(None),
            has_left: Cell::default(),
            page_due: Cell::new(None),
            is_turning: Cell::new(false),
        }
    }

    pub(super) fn begin(&self) {
        self.rest();
        self.has_left.take();
        self.page_due.take();
        self.is_turning.take();
    }

    pub(super) fn wait(&self) {
        self.ticks.get();
    }

    pub(super) fn rest(&self) {
        self.seconds_since_last(false);
    }

    pub(super) fn is_turning(&self) -> bool {
        self.is_turning.get()
    }

    pub(super) fn follow_page(&self, list: Option<NodeRef>) {
        self.is_turning.set(list.is_some_and(is_coasting));
    }

    pub(super) fn keep_scrolling(&self, hover: Option<&Hover>) -> bool {
        let own = hover.and_then(|hover| self.pull_of_list(hover));
        let around = hover.and_then(|hover| self.pull_around(hover));
        let goes_on = self.is_turning.get() || own.is_some() || around.is_some();
        let seconds = self.seconds_since_last(goes_on);
        if let Some(pull) = own {
            scroll_content(
                pull.scroller,
                pull.axis,
                pull.part_of_fastest * FASTEST * seconds,
            );
        }
        match around {
            Some(pull) if pull.has_stops => self.turn(pull),
            Some(pull) => {
                let by = pull.part_of_fastest * FASTEST_AROUND * seconds;
                scroll_content(pull.scroller, pull.axis, by);
            }
            None => self.page_due.set(None),
        }
        goes_on
    }

    fn turn(&self, pull: Pull) {
        let now = clock::now();
        let due = self.page_due.get().unwrap_or(now + UNTIL_A_PAGE_TURNS);
        if now < due {
            return self.page_due.set(Some(due));
        }
        self.page_due.set(Some(now + BETWEEN_PAGES));
        self.is_turning.set(true);
        flick_to_next_stop(pull.scroller, pull.axis, pull.part_of_fastest > 0.0);
    }

    // Only while the place of the item is in sight: an app that keeps it there would lose its row.
    fn pull_of_list(&self, hover: &Hover) -> Option<Pull> {
        let Hover {
            held, copy, under, ..
        } = hover;
        let (axis, [start, end]) = (under.axis, under.list_ends);
        let [from, length] =
            [[copy.x, copy.y], [copy.w, copy.h]].map(|[x, y]| axis.component(x, y));
        let before = (start + EDGE - from).max(0.0);
        let after = (from + length - (end - EDGE)).max(0.0);
        let past = self.allowed(axis, [before, after], from - held.from[axis as usize]);
        let [place_start, place_end] = under.row_ends;
        let is_left_behind = if past > 0.0 {
            place_end < start
        } else {
            place_start > end
        };
        (past != 0.0 && !is_left_behind).then_some(Pull {
            scroller: hover.list.target()?,
            axis,
            part_of_fastest: (past / EDGE).clamp(-1.0, 1.0),
            has_stops: false,
        })
    }

    // The finger counts there, and not the row, which may be nearly as wide as what it is in.
    fn pull_around(&self, hover: &Hover) -> Option<Pull> {
        let Hover { held, copy, .. } = hover;
        scrollers_around(hover.list).into_iter().find_map(|around| {
            let side = around.axis as usize;
            let at = around.axis.component(copy.x, copy.y);
            let (finger, gone) = (at + held.grip[side], at - held.from[side]);
            let [start, end] = around.view;
            let edge = EDGE.min((end - start) / 4.0);
            let near = [start + edge - finger, finger - (end - edge)];
            let near = [0, 1].map(|end| {
                if around.has_way[end] {
                    near[end].max(0.0)
                } else {
                    0.0
                }
            });
            let past = self.allowed(around.axis, near, gone);
            (past != 0.0).then_some(Pull {
                scroller: around.scroller,
                axis: around.axis,
                part_of_fastest: (past / edge).clamp(-1.0, 1.0),
                has_stops: around.has_stops,
            })
        })
    }

    fn allowed(&self, axis: Axis, near: [f32; 2], gone: f32) -> f32 {
        let mut has_left = self.has_left.get();
        let toward = [-gone, gone];
        for (end, may) in has_left[axis as usize].iter_mut().enumerate() {
            *may |= near[end] == 0.0 || toward[end] > WAY_BEFORE_IT_SCROLLS;
        }
        self.has_left.set(has_left);
        let [before, after] = near;
        let [may_go_back, may_go_on] = has_left[axis as usize];
        let before = if may_go_back { before } else { 0.0 };
        let after = if may_go_on { after } else { 0.0 };
        after - before
    }

    fn seconds_since_last(&self, goes_on: bool) -> f32 {
        if !goes_on && self.last.get().is_none() {
            return 0.0;
        }
        let now = clock::now();
        let last = self.last.replace(goes_on.then_some(now));
        match last {
            None if goes_on => {
                repeat(self.ticks, 1.0, 1.0);
            }
            Some(_) if !goes_on => {
                stop_animation(self.ticks);
            }
            _ => {}
        }
        let since = last.map_or(0.0, |last| now.duration_since(last).as_secs_f32());
        since.min(LONGEST_STEP)
    }
}

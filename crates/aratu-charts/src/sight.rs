//! The part of long data that a chart shows: a finger drags it, and two make it longer or shorter.

use std::cell::Cell;
use std::rc::Rc;

use aratu_ui::{
    Element, Memo, PanPhase, Pinch, Signal, horizontal_scroll, is_right_to_left, row, signal,
    untrack,
};

use crate::data::Data;
use crate::plan::{Plan, Shared};
use crate::scales::Scales;

const LEAST_ITEMS: f64 = 3.0;

#[derive(Clone, Copy)]
pub(crate) struct Sight {
    usual_items: usize,
    pinched_length: Signal<Option<f64>>,
    points_from_the_left: Signal<f64>,
}

#[derive(Clone, Copy)]
pub(crate) struct Stage {
    pub(crate) plan: Memo<Shared>,
    pub(crate) sight: Option<Sight>,
}

impl Stage {
    pub(crate) fn with<R>(self, f: impl FnOnce(&Plan, &Scales) -> R) -> R {
        self.plan.with(|Shared(plan)| {
            let mut scales = plan.layout.scales;
            scales.reach = self.sight.map_or(scales.reach, |sight| sight.reach(plan));
            f(plan, &scales)
        })
    }
}

fn length_of(data: &Data) -> f64 {
    let [first, last] = data.reach();
    last - first
}

impl Sight {
    pub(crate) fn new(items: usize) -> Self {
        Self {
            usual_items: items.max(1),
            pinched_length: signal(None),
            points_from_the_left: signal(0.0),
        }
    }

    pub(crate) fn length_in(self, data: &Data) -> f64 {
        let whole = length_of(data);
        let usual = whole * self.usual_items as f64 / data.len().max(1) as f64;
        self.pinched_length.get().unwrap_or(usual).min(whole)
    }

    pub(crate) fn reach(self, plan: &Plan) -> [f64; 2] {
        let ([first, last], length) = (plan.data.reach(), plan.layout.length);
        let before = plan.layout.scales.length_of(1.0) * self.points_from_the_left.get();
        if plan.layout.scales.is_mirrored {
            [last - before - length, last - before]
        } else {
            [first + before, first + before + length]
        }
    }

    pub(crate) fn go_to_what_is_not_seen(self, plan: &Plan, at: f64) {
        let [from, to] = untrack(|| self.reach(plan));
        if (from..=to).contains(&at) {
            return;
        }
        let [first, last] = plan.data.reach();
        let is_mirrored = plan.layout.scales.is_mirrored;
        let before = if is_mirrored { last - at } else { at - first };
        let in_the_middle = before - plan.layout.length / 2.0;
        let points = in_the_middle / plan.layout.scales.length_of(1.0);
        self.points_from_the_left.set(points.max(0.0));
    }

    // It has nothing in it, and gives what is under it the ways of a list.
    pub(crate) fn scroller(self, plan: Memo<Shared>) -> Element {
        let of = move |read: fn(&Plan) -> f32| move || plan.with(|Shared(plan)| read(plan));
        let whole = |plan: &Plan| {
            let points = length_of(&plan.data) / plan.layout.scales.length_of(1.0);
            points as f32
        };
        let scroller = horizontal_scroll()
            .left_to_right()
            .absolute()
            .top(0.0)
            .bottom(0.0)
            .left(of(|plan| plan.layout.scales.plot.x))
            .width(of(|plan| plan.layout.scales.plot.w))
            .position(self.points_from_the_left)
            .child(row().shrink(0.0).width(of(whole)));
        if untrack(is_right_to_left) {
            scroller
        } else {
            scroller.stick_to_end()
        }
    }

    pub(crate) fn zoomed_by_hand(self, chart: Element, plan: Memo<Shared>) -> Element {
        let held: Rc<Cell<Option<[f64; 2]>>> = Rc::default();
        chart.on_pinch(move |pinch: Pinch| {
            let Shared(plan) = plan.get_untracked();
            let now = || {
                [
                    plan.layout.length,
                    self.points_from_the_left.get_untracked(),
                ]
            };
            let [length, points] = held.get().unwrap_or_else(now);
            held.set((pinch.phase == PanPhase::Moved).then_some([length, points]));
            let (whole, plot) = (length_of(&plan.data), plan.layout.scales.plot);
            let least = whole * LEAST_ITEMS / plan.data.len().max(1) as f64;
            let to = length / f64::from(pinch.scale).max(1e-3);
            let to = to.max(least).min(whole);
            let about = f64::from(pinch.about[0] + pinch.size[0] / 2.0 - plot.x);
            let there = (points + about) * length / to - about - f64::from(pinch.by[0]);
            let most = (whole / to - 1.0) * f64::from(plot.w);
            self.pinched_length.set(Some(to));
            self.points_from_the_left.set(there.min(most).max(0.0));
        })
    }
}

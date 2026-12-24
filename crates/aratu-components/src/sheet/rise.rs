//! How far a sheet has come up, and where a finger or a spring takes it.

use std::cell::Cell;
use std::rc::Rc;

use aratu_ui::{
    InnerDrag, Pan, PanPhase, Signal, Spring, effect, signal, spring, spring_from, stop_animation,
    system_bars, untrack, window_safe_area, window_size,
};

const TOP_MARGIN: f32 = 12.0;
const MOTION: Spring = Spring::new(3.2, 1.0);
const PROJECTION_SECONDS: f32 = 0.2;
const RESISTANCE: f32 = 0.08;

pub(super) struct Rise {
    pub(super) is_open: Signal<bool>,
    pub(super) is_dismissible: bool,
    pub(super) stops: Rc<[f32]>,
    pub(super) stop: Signal<usize>,
    pub(super) hidden: Signal<f32>,
    pub(super) panel: Signal<[f32; 2]>,
    part: Signal<f32>,
    opens_at_first: bool,
    aim: Cell<Option<usize>>,
    held: Cell<Option<f32>>,
    panned: Cell<f32>,
}

pub(super) fn whole_height() -> f32 {
    window_size()[1] - window_safe_area().top - TOP_MARGIN
}

fn keyboard_height() -> f32 {
    (window_safe_area().bottom - system_bars().bottom).max(0.0)
}

impl Rise {
    pub(super) fn new(
        is_open: Signal<bool>,
        is_dismissible: bool,
        stops: Rc<[f32]>,
        stop: Option<Signal<usize>>,
    ) -> Self {
        let is_there = is_open.get_untracked();
        let opens_at_first = stop.is_none();
        let stop = stop.unwrap_or_else(|| signal(0));
        Self {
            is_open,
            is_dismissible,
            stops,
            stop,
            hidden: signal(if is_there { 0.0 } else { 1.0 }),
            panel: signal([0.0; 2]),
            part: signal(0.0),
            opens_at_first,
            aim: Cell::new(None),
            held: Cell::new(None),
            panned: Cell::new(0.0),
        }
    }

    pub(super) fn follow_signals(self: &Rc<Self>) {
        let rise = Rc::clone(self);
        effect(move || {
            let is_open = rise.is_open.get();
            let target = if is_open { 0.0 } else { 1.0 };
            let hidden = rise.hidden.get_untracked();
            if is_open && hidden >= 1.0 {
                rise.aim.set(None);
                if rise.opens_at_first {
                    rise.stop.set(0);
                }
            }
            if hidden != target {
                spring(rise.hidden, target, MOTION);
            }
        });
        let rise = Rc::clone(self);
        effect(move || {
            let last = rise.stops.len().saturating_sub(1);
            let (stop, is_open) = (rise.stop.get().min(last), rise.is_open.get());
            let Some(part) = rise.stops.get(stop).filter(|_| is_open) else {
                return;
            };
            match rise.aim.replace(Some(stop)) {
                None => rise.part.set(*part),
                Some(before) if before != stop => spring(rise.part, *part, MOTION),
                Some(_) => {}
            }
        });
    }

    pub(super) fn height(&self) -> f32 {
        let whole = whole_height();
        (self.part.get() * whole + keyboard_height()).min(whole)
    }

    fn height_at(&self, stop: usize) -> f32 {
        let part = self.stops.get(stop);
        part.map_or_else(
            || self.panel.get_untracked()[1],
            |part| untrack(|| (part * whole_height() + keyboard_height()).min(whole_height())),
        )
    }

    fn lowest(&self) -> f32 {
        self.height_at(0)
    }

    fn highest(&self) -> f32 {
        self.height_at(self.stops.len().saturating_sub(1))
    }

    fn shown(&self) -> f32 {
        let height = if self.stops.is_empty() {
            self.lowest()
        } else {
            untrack(|| self.height())
        };
        height * (1.0 - self.hidden.get_untracked())
    }

    fn held(&self) -> f32 {
        self.held.get().unwrap_or_else(|| {
            stop_animation(self.hidden);
            stop_animation(self.part);
            let shown = self.shown();
            self.held.set(Some(shown));
            shown
        })
    }

    fn hold(&self, held: f32) {
        self.held.set(Some(held));
        let (lowest, highest) = (self.lowest(), self.highest());
        let shown = if held > highest {
            highest + (held - highest) * RESISTANCE
        } else if held < lowest && !self.is_dismissible {
            lowest + (held - lowest) * RESISTANCE
        } else {
            held
        };
        if self.stops.is_empty() || shown < lowest {
            self.part.set(self.stops.first().copied().unwrap_or(0.0));
            self.hidden.set(1.0 - shown / lowest.max(1.0));
        } else {
            let whole = untrack(whole_height).max(1.0);
            self.part.set((shown - untrack(keyboard_height)) / whole);
            self.hidden.set(0.0);
        }
    }

    pub(super) fn pan(&self, pan: Pan) {
        let by = pan.by[1] - self.panned.replace(pan.by[1]);
        self.hold(self.held() - by);
        match pan.phase {
            PanPhase::Moved => {}
            PanPhase::Released => self.settle(-pan.speed[1]),
            PanPhase::Cancelled => self.settle(0.0),
        }
    }

    pub(super) fn take_inner_drag(&self, drag: InnerDrag) -> f32 {
        match drag {
            InnerDrag::Before(by) if by > 0.0 && self.shown() < self.highest() => {
                let held = self.held();
                let to = (held + by).min(self.highest());
                self.hold(to);
                to - held
            }
            InnerDrag::Left(by) if by < 0.0 => {
                self.hold(self.held() + by);
                by
            }
            InnerDrag::Released(speed) if self.held.get().is_some() => {
                let is_between = self.shown() < self.highest();
                self.settle(speed);
                if is_between { speed } else { 0.0 }
            }
            _ => 0.0,
        }
    }

    // `speed` is in points per second, and positive on the way up.
    fn settle(&self, speed: f32) {
        self.panned.set(0.0);
        self.held.set(None);
        let shown = self.shown();
        let aim = shown + speed * PROJECTION_SECONDS;
        let away = |stop: &usize| (self.height_at(*stop) - aim).abs();
        let stops = 0..self.stops.len().max(1);
        let stop = stops.min_by(|one, other| away(one).total_cmp(&away(other)));
        let stop = stop.unwrap_or(0);
        let (height, lowest) = (shown.max(self.lowest()).max(1.0), self.lowest().max(1.0));
        if self.is_dismissible && aim < self.height_at(stop) / 2.0 && stop == 0 {
            spring_from(self.hidden, 1.0, -speed / height, MOTION);
            return self.is_open.set(false);
        }
        let is_low = self.hidden.get_untracked() != 0.0;
        if is_low {
            spring_from(self.hidden, 0.0, -speed / lowest, MOTION);
        }
        if let Some(part) = self.stops.get(stop) {
            let speed = if is_low { 0.0 } else { speed };
            spring_from(self.part, *part, speed / untrack(whole_height), MOTION);
        }
        self.aim.set(Some(stop));
        self.stop.set(stop);
    }
}

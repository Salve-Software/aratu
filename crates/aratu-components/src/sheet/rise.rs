//! How far a sheet has come up, and where a finger or a spring takes it.

use std::cell::Cell;
use std::rc::Rc;

use aratu_ui::{
    InnerDrag, Pan, PanPhase, Signal, Spring, effect, hide_keyboard, signal, spring, spring_from,
    stop_animation, system_bars, untrack, window_safe_area, window_size,
};

use super::look::SheetLook;
use super::places::Places;
use super::shape::Shape;

pub(super) const MAX_WIDTH: f32 = 560.0;
const NEARLY_WHOLE: f32 = 12.0;
const MOTION: Spring = Spring::new(3.2, 1.0);
const PROJECTION_SECONDS: f32 = 0.2;
const RESISTANCE: f32 = 0.08;
const NEARLY_GONE: f32 = 0.05;

pub(super) struct Rise {
    pub(super) is_open: Signal<bool>,
    pub(super) is_dismissible: bool,
    pub(super) stops: Rc<[f32]>,
    pub(super) hidden: Signal<f32>,
    pub(super) panel: Signal<[f32; 2]>,
    pub(super) look: SheetLook,
    pub(super) places: Places,
    stop: Signal<usize>,
    part: Signal<f32>,
    opens_at_first: bool,
    aim: Cell<Option<usize>>,
    held: Cell<Option<f32>>,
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
        look: SheetLook,
    ) -> Self {
        let hidden = signal(if is_open.get_untracked() { 0.0 } else { 1.0 });
        let opens_at_first = stop.is_none();
        let stop = stop.unwrap_or_else(|| signal(0));
        Self {
            is_open,
            is_dismissible,
            stops,
            hidden,
            panel: signal([0.0; 2]),
            look,
            places: Places::by(hidden),
            stop,
            part: signal(0.0),
            opens_at_first,
            aim: Cell::new(None),
            held: Cell::new(None),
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
                hide_keyboard();
                rise.fade_from_rest();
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

    pub(super) fn whole_height(&self) -> f32 {
        let top = window_safe_area().top + self.look.top_margin;
        window_size()[1] - top - self.starts_lower_by()
    }

    fn height_of(&self, part: f32) -> f32 {
        let whole = self.whole_height();
        (part * whole + keyboard_height()).min(whole)
    }

    pub(super) fn height(&self) -> f32 {
        if self.stops.is_empty() {
            self.panel.get()[1]
        } else {
            self.height_of(self.part.get())
        }
    }

    fn height_at(&self, stop: usize) -> f32 {
        let part = self.stops.get(stop);
        part.map_or_else(|| self.panel.get()[1], |part| self.height_of(*part))
    }

    fn highest_stop(&self) -> usize {
        self.stops.len().saturating_sub(1)
    }

    pub(super) fn shape(&self) -> Shape {
        let [window, _] = window_size();
        let (width, margin) = (window.min(MAX_WIDTH), self.look.margin);
        let too_wide = (width + 2.0 * margin - window).max(0.0);
        let highest = self.height_at(self.highest_stop());
        let below = self.highest_stop().checked_sub(1);
        let below = below.map_or(highest, |stop| self.height_at(stop));
        let is_whole = highest > self.whole_height() - NEARLY_WHOLE;
        Shape {
            margin,
            shrinks_by: too_wide / width.max(1.0),
            attaches_between: is_whole.then_some([below, highest]),
        }
    }

    fn reach_at(&self, stop: usize) -> f32 {
        self.shape().reach(self.height_at(stop))
    }

    fn lowest(&self) -> f32 {
        self.reach_at(0)
    }

    fn highest(&self) -> f32 {
        self.reach_at(self.highest_stop())
    }

    // What is hidden slides down by its own height, and closes the margin under it.
    fn shown(&self) -> f32 {
        let (height, hidden) = (self.height(), self.places.away());
        let shape = self.shape();
        let margin = shape.margin * (1.0 - shape.wholeness(height));
        shape.reach(height) - hidden * (height + margin + self.shadow_over_top())
    }

    pub(super) fn shadow_over_top(&self) -> f32 {
        let shadow = self.look.shadow;
        shadow.map_or(0.0, |shadow| {
            (shadow.blur + shadow.spread - shadow.offset[1]).max(0.0)
        })
    }

    pub(super) fn is_in_sight(&self) -> bool {
        self.is_open.get() || self.hidden.get() < 1.0 - NEARLY_GONE
    }

    fn held(&self) -> f32 {
        self.held.get().unwrap_or_else(|| {
            stop_animation(self.hidden);
            stop_animation(self.part);
            self.be_moved();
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
            let height = self.height_at(0);
            let shape = self.shape();
            let margin = shape.margin * (1.0 - shape.wholeness(height));
            self.part.set(self.stops.first().copied().unwrap_or(0.0));
            self.hidden
                .set((lowest - shown) / (height + margin + self.shadow_over_top()).max(1.0));
        } else {
            let height = self.shape().height_for(shown);
            let whole = self.whole_height().max(1.0);
            self.part.set((height - keyboard_height()) / whole);
            self.hidden.set(0.0);
        }
    }

    pub(super) fn pan(&self, pan: Pan) {
        untrack(|| {
            self.hold(self.held() - pan.step[1]);
            match pan.phase {
                PanPhase::Moved => {}
                PanPhase::Released => self.settle(-pan.speed[1]),
                PanPhase::Cancelled => self.settle(0.0),
            }
        });
    }

    pub(super) fn take_inner_drag(&self, drag: InnerDrag) -> f32 {
        untrack(|| self.take(drag))
    }

    // A finger goes farther in what is in a sheet that is smaller than it was laid out.
    fn take(&self, drag: InnerDrag) -> f32 {
        let scale = self.shape().scale(self.height());
        match drag {
            InnerDrag::Before(by) if by > 0.0 && self.shown() < self.highest() => {
                let held = self.held();
                let to = (held + by * scale).min(self.highest());
                self.hold(to);
                (to - held) / scale
            }
            InnerDrag::Left(by) if by < 0.0 => {
                self.hold(self.held() + by * scale);
                by
            }
            InnerDrag::Released(speed) if self.held.get().is_some() => {
                let is_between = self.shown() < self.highest();
                self.settle(speed * scale);
                if is_between { speed } else { 0.0 }
            }
            _ => 0.0,
        }
    }

    fn settle(&self, speed_up: f32) {
        self.held.set(None);
        let shown = self.shown();
        if !self.is_open.get_untracked() {
            let speed = -speed_up / self.lowest().max(1.0);
            return spring_from(self.hidden, 1.0, speed, MOTION);
        }
        let aim = shown + speed_up * PROJECTION_SECONDS;
        let away = |stop: &usize| (self.reach_at(*stop) - aim).abs();
        let stops = 0..self.stops.len().max(1);
        let stop = stops.min_by(|one, other| away(one).total_cmp(&away(other)));
        let stop = stop.unwrap_or(0);
        let (height, lowest) = (shown.max(self.lowest()).max(1.0), self.lowest().max(1.0));
        if self.is_dismissible && aim < self.reach_at(stop) / 2.0 && stop == 0 {
            spring_from(self.hidden, 1.0, -speed_up / height, MOTION);
            return self.is_open.set(false);
        }
        let is_low = self.hidden.get() != 0.0;
        if is_low {
            spring_from(self.hidden, 0.0, -speed_up / lowest, MOTION);
        }
        if let Some(part) = self.stops.get(stop) {
            let speed = if is_low { 0.0 } else { speed_up };
            spring_from(self.part, *part, speed / self.whole_height(), MOTION);
        }
        self.aim.set(Some(stop));
        self.stop.set(stop);
    }
}

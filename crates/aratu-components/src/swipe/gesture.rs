//! How a drag moves a row, and what it does once it is let go.

use std::cell::Cell;
use std::f32::consts::TAU;

use aratu_ui::{
    Haptic, Pan, PanPhase, Signal, Spring, haptic, spring, spring_from, stop_animation,
};

use super::SwipeAction;

pub(super) const ACTION_WIDTH: f32 = 80.0;
const FAR: f32 = 0.6;
const LEAST_PAST_OPEN: f32 = 40.0;
const RESISTANCE: f32 = 0.15;
const PROJECTION_SECONDS: f32 = 0.2;
const FREQUENCY: f32 = 3.2;
const MOTION: Spring = Spring::new(FREQUENCY, 1.0);

pub(super) struct Swipe {
    pub(super) sides: [Vec<SwipeAction>; 2],
    pub(super) only_taps: bool,
    pub(super) offset: Signal<f32>,
    pub(super) is_far: Signal<bool>,
    pub(super) is_leaving: Signal<bool>,
    pub(super) grabbed: Cell<Option<f32>>,
}

impl Swipe {
    fn side(&self, offset: f32) -> &[SwipeAction] {
        &self.sides[usize::from(offset < 0.0)]
    }

    fn open_width(&self, offset: f32) -> f32 {
        self.side(offset).len() as f32 * ACTION_WIDTH
    }

    fn grab(&self) -> f32 {
        stop_animation(self.offset);
        self.is_leaving.set(false);
        let from = self.offset.get_untracked();
        if from == 0.0 {
            self.is_far.set(false);
        }
        from
    }

    pub(super) fn drag(&self, pan: Pan) {
        let from = self.grabbed.take().unwrap_or_else(|| self.grab());
        let width = pan.size[0].max(1.0);
        let offset = self.held_at(from, from + pan.by[0]);
        self.offset.set(offset);
        self.reach(offset, width);
        match pan.phase {
            PanPhase::Moved => self.grabbed.set(Some(from)),
            PanPhase::Released if self.is_far.get_untracked() => self.do_first(width, pan.speed[0]),
            PanPhase::Released | PanPhase::Cancelled => self.rest(from, pan.speed[0]),
        }
    }

    fn held_at(&self, from: f32, to: f32) -> f32 {
        let open = self.open_width(to);
        let most = if open == 0.0 || has_crossed(from, to) {
            0.0
        } else if self.only_taps {
            open
        } else {
            f32::INFINITY
        };
        let past = (to.abs() - most).max(0.0);
        (to.abs().min(most) + past * RESISTANCE).copysign(to)
    }

    fn reach(&self, offset: f32, width: f32) {
        let far = (width * FAR).max(self.open_width(offset) + LEAST_PAST_OPEN);
        let can_do = !self.only_taps && !self.side(offset).is_empty();
        let is_far = can_do && offset.abs() >= far;
        if is_far != self.is_far.get_untracked() {
            haptic(Haptic::Light);
            self.is_far.set(is_far);
        }
    }

    fn rest(&self, from: f32, speed: f32) {
        let offset = self.offset.get_untracked();
        let open = self.open_width(offset);
        let thrown = (offset + speed * PROJECTION_SECONDS) * offset.signum();
        let stays_open = open > 0.0 && thrown > open / 2.0;
        if stays_open && !has_crossed(from, offset) {
            spring_from(self.offset, open.copysign(offset), speed, MOTION);
        } else {
            self.slide_to(0.0, speed);
        }
    }

    // A critically damped spring that starts faster than this goes past its end.
    fn slide_to(&self, to: f32, speed: f32) {
        let fastest = (to - self.offset.get_untracked()).abs() * TAU * FREQUENCY;
        spring_from(self.offset, to, speed.clamp(-fastest, fastest), MOTION);
    }

    fn do_first(&self, width: f32, speed: f32) {
        let offset = self.offset.get_untracked();
        let Some(action) = self.side(offset).first() else {
            return;
        };
        if action.is_destructive {
            self.is_leaving.set(true);
            self.slide_to(width.copysign(offset), speed);
        } else {
            self.slide_to(0.0, speed);
        }
        (action.run)();
    }

    pub(super) fn close(&self) {
        if self.grabbed.get().is_none() && self.offset.get_untracked() != 0.0 {
            self.is_leaving.set(false);
            stop_animation(self.offset);
            spring(self.offset, 0.0, MOTION);
        }
    }

    pub(super) fn reset(&self) {
        self.grabbed.set(None);
        if self.offset.get_untracked() != 0.0 {
            stop_animation(self.offset);
            self.is_leaving.set(false);
            self.offset.set(0.0);
        }
    }
}

fn has_crossed(from: f32, to: f32) -> bool {
    from * to < 0.0
}

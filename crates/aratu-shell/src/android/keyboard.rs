//! Moves the content along with the soft keyboard.

use std::time::{Duration, Instant};

use aratu_android::KeyboardMotion;

use super::Runner;
use super::painter::state::KeyboardSync;
use crate::App;
use crate::keyboard_animation::{KeyboardAnimation, RefreshPeriod};
use crate::keyboard_drag::{KeyboardDrag, slow_down};

const MAX_KEYBOARD_STEP: u32 = 3;
const MAX_FRAMES_AHEAD: u32 = 3;

pub(super) enum MovingKeyboard {
    Held(HeldKeyboard),
    Sliding(KeyboardAnimation),
}

impl MovingKeyboard {
    pub(super) fn height_at(&self, when: Instant) -> i32 {
        match self {
            Self::Held(held) => held.height,
            Self::Sliding(slide) => slide.height_at(when),
        }
    }

    pub(super) fn inset_at(&self, when: Instant) -> i32 {
        match self {
            Self::Held(held) => held.height.max(held.min_inset),
            Self::Sliding(slide) => slide.inset_at(when),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct HeldKeyboard {
    pub(super) whole: i32,
    pub(super) height: i32,
    pub(super) drawn: i32,
    pub(super) min_inset: i32,
}

impl HeldKeyboard {
    pub(super) fn part_hidden(&self) -> f32 {
        1.0 - self.height as f32 / self.whole.max(1) as f32
    }
}

impl<A: App> Runner<A> {
    pub(super) fn draw_for_refresh(&mut self, refresh: Instant) {
        match self.keyboard.take() {
            None => {
                self.drawn_for = refresh;
                self.painter.begin_refresh(refresh, KeyboardSync::None);
                self.draw();
            }
            Some(moving) if self.painter.is_behind() => {
                self.keyboard = Some(moving);
                self.request_next_frame();
            }
            Some(MovingKeyboard::Held(held)) => self.draw_held(held, refresh),
            Some(MovingKeyboard::Sliding(slide)) => self.draw_slide(slide, refresh),
        }
    }

    fn draw_held(&mut self, mut held: HeldKeyboard, refresh: Instant) {
        self.refresh_period.see(refresh);
        self.drawn_for = refresh;
        let with = if held.drawn == held.height {
            KeyboardSync::None
        } else {
            self.drive_keyboard(held.height, held.part_hidden(), false)
        };
        held.drawn = held.height;
        self.keyboard = Some(MovingKeyboard::Held(held));
        self.painter.begin_refresh(refresh, with);
        self.draw();
        self.painter.flush_keyboard();
    }

    fn draw_slide(&mut self, mut slide: KeyboardAnimation, refresh: Instant) {
        self.refresh_period.see(refresh);
        let period = self.refresh_period.length();
        let with = if slide.is_driven {
            let sets_off = self.drawn_for == slide.start;
            let most = period * if sets_off { 1 } else { MAX_KEYBOARD_STEP };
            let since = refresh.saturating_duration_since(self.drawn_for);
            slide.delay(since.saturating_sub(most));
            self.drawn_for = refresh;
            let (height, part) = (slide.height_at(refresh), slide.progress(refresh));
            self.drive_keyboard(height, part, slide.is_over(refresh))
        } else {
            let whole = self.painter.frame_latency().as_nanos() / period.as_nanos();
            let ahead = 1 + u32::try_from(whole)
                .unwrap_or(MAX_FRAMES_AHEAD)
                .min(MAX_FRAMES_AHEAD);
            self.drawn_for = refresh + period * ahead;
            KeyboardSync::Observed(self.drawn_for.checked_sub(period / 2).unwrap())
        };
        let over = slide.is_over(self.drawn_for);
        self.keyboard = Some(MovingKeyboard::Sliding(slide));
        self.painter.begin_refresh(refresh, with);
        self.draw();
        self.painter.flush_keyboard();
        if over {
            self.keyboard = None;
        } else {
            self.request_next_frame();
        }
    }

    fn drive_keyboard(&self, height: i32, part: f32, over: bool) -> KeyboardSync {
        let Some(bridge) = self.bridge.clone() else {
            return KeyboardSync::None;
        };
        KeyboardSync::Driven {
            refresh: self.refresh_period.length(),
            moves: Box::new(move || bridge.move_keyboard(height, part, over)),
        }
    }

    pub(super) fn keyboard_moving(&mut self, motion: KeyboardMotion) {
        let is_driven = motion.start.is_none();
        let from = match &self.keyboard {
            Some(MovingKeyboard::Sliding(slide)) if !(slide.is_driven && is_driven) => motion.from,
            Some(moving) => moving.height_at(self.drawn_for),
            None => motion.from,
        };
        self.refresh_period = RefreshPeriod::new(motion.refresh_period);
        let Some(to) = motion.to else {
            let drag = self.keyboard_drag.as_ref();
            self.keyboard = Some(MovingKeyboard::Held(HeldKeyboard {
                whole: motion.from,
                height: drag.map_or(from, KeyboardDrag::height),
                drawn: from,
                min_inset: motion.min_inset,
            }));
            return self.request_next_frame();
        };
        if is_driven {
            self.drawn_for = Instant::now();
        }
        if let Some([_, _, _, bottom]) = &mut self.insets {
            *bottom = to.max(motion.min_inset);
        }
        let speed = self.thrown_at.take().unwrap_or(0.0);
        let (duration, curve) = if is_driven && from == to {
            (Duration::ZERO, Vec::new())
        } else if speed > 0.0 {
            slow_down(to - from, speed, motion.duration)
        } else {
            (motion.duration, motion.curve)
        };
        self.keyboard = Some(MovingKeyboard::Sliding(KeyboardAnimation {
            from,
            to,
            min_inset: motion.min_inset,
            start: motion.start.unwrap_or(self.drawn_for),
            duration,
            curve,
            is_driven,
        }));
        self.request_next_frame();
    }

    pub(super) fn set_held_height(&mut self, height: i32) {
        if let Some(MovingKeyboard::Held(held)) = &mut self.keyboard
            && held.height != height
        {
            held.height = height;
            self.request_frame();
        }
    }

    pub(super) fn finish_keyboard(&mut self) {
        let end = match self.keyboard.take() {
            Some(MovingKeyboard::Held(held)) => held.whole,
            Some(MovingKeyboard::Sliding(slide)) if slide.is_driven => slide.to,
            _ => return,
        };
        self.keyboard_drag = None;
        if let Some(bridge) = &self.bridge {
            bridge.move_keyboard(end, 1.0, true);
        }
    }
}

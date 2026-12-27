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

pub(super) struct SoftKeyboard {
    moving: Option<MovingKeyboard>,
    pub(super) drag: Option<KeyboardDrag>,
    pub(super) thrown_at: Option<f32>,
    drawn_for: Instant,
    refresh_period: RefreshPeriod,
}

impl SoftKeyboard {
    pub(super) fn new() -> Self {
        Self {
            moving: None,
            drag: None,
            thrown_at: None,
            drawn_for: Instant::now(),
            refresh_period: RefreshPeriod::default(),
        }
    }

    pub(super) fn is_moving(&self) -> bool {
        self.moving.is_some()
    }

    pub(super) fn has_arrived(&mut self) {
        (self.moving, self.drag, self.thrown_at) = (None, None, None);
    }

    pub(super) fn inset(&self) -> Option<i32> {
        let moving = self.moving.as_ref()?;
        Some(moving.inset_at(self.drawn_for))
    }

    pub(super) fn whole_height_if_held(&self) -> Option<i32> {
        match &self.moving {
            Some(MovingKeyboard::Held(held)) => Some(held.whole),
            _ => None,
        }
    }
}

enum MovingKeyboard {
    Held(HeldKeyboard),
    Sliding(KeyboardAnimation),
}

impl MovingKeyboard {
    fn height_at(&self, when: Instant) -> i32 {
        match self {
            Self::Held(held) => held.height,
            Self::Sliding(slide) => slide.height_at(when),
        }
    }

    fn inset_at(&self, when: Instant) -> i32 {
        match self {
            Self::Held(held) => held.height.max(held.min_inset),
            Self::Sliding(slide) => slide.inset_at(when),
        }
    }
}

#[derive(Clone, Copy)]
struct HeldKeyboard {
    whole: i32,
    height: i32,
    drawn: i32,
    min_inset: i32,
}

impl HeldKeyboard {
    fn part_hidden(&self) -> f32 {
        1.0 - self.height as f32 / self.whole.max(1) as f32
    }
}

impl<A: App> Runner<A> {
    pub(super) fn draw_for_refresh(&mut self, refresh: Instant) {
        match self.keyboard.moving.take() {
            None => {
                self.keyboard.drawn_for = refresh;
                self.painter.begin_refresh(refresh, KeyboardSync::None);
                self.draw();
            }
            Some(moving) if self.painter.is_behind() => {
                self.keyboard.moving = Some(moving);
                self.request_next_frame();
            }
            Some(MovingKeyboard::Held(held)) => self.draw_held(held, refresh),
            Some(MovingKeyboard::Sliding(slide)) => self.draw_slide(slide, refresh),
        }
    }

    fn draw_held(&mut self, mut held: HeldKeyboard, refresh: Instant) {
        self.keyboard.refresh_period.see(refresh);
        self.keyboard.drawn_for = refresh;
        let with = if held.drawn == held.height {
            KeyboardSync::None
        } else {
            self.drive_keyboard(held.height, held.part_hidden(), false)
        };
        held.drawn = held.height;
        self.keyboard.moving = Some(MovingKeyboard::Held(held));
        self.painter.begin_refresh(refresh, with);
        self.draw();
        self.painter.flush_keyboard();
    }

    fn draw_slide(&mut self, mut slide: KeyboardAnimation, refresh: Instant) {
        self.keyboard.refresh_period.see(refresh);
        let period = self.keyboard.refresh_period.length();
        let with = if slide.is_driven {
            let sets_off = self.keyboard.drawn_for == slide.start;
            let most = period * if sets_off { 1 } else { MAX_KEYBOARD_STEP };
            let since = refresh.saturating_duration_since(self.keyboard.drawn_for);
            slide.delay(since.saturating_sub(most));
            self.keyboard.drawn_for = refresh;
            let (height, part) = (slide.height_at(refresh), slide.progress(refresh));
            self.drive_keyboard(height, part, slide.is_over(refresh))
        } else {
            let whole = self.painter.frame_latency().as_nanos() / period.as_nanos();
            let ahead = 1 + u32::try_from(whole)
                .unwrap_or(MAX_FRAMES_AHEAD)
                .min(MAX_FRAMES_AHEAD);
            self.keyboard.drawn_for = refresh + period * ahead;
            KeyboardSync::Observed(self.keyboard.drawn_for.checked_sub(period / 2).unwrap())
        };
        let over = slide.is_over(self.keyboard.drawn_for);
        self.keyboard.moving = Some(MovingKeyboard::Sliding(slide));
        self.painter.begin_refresh(refresh, with);
        self.draw();
        self.painter.flush_keyboard();
        if over {
            self.keyboard.moving = None;
        } else {
            self.request_next_frame();
        }
    }

    fn drive_keyboard(&self, height: i32, part: f32, over: bool) -> KeyboardSync {
        let bridge = self.bridge.clone();
        KeyboardSync::Driven {
            refresh: self.keyboard.refresh_period.length(),
            moves: Box::new(move || bridge.move_keyboard(height, part, over)),
        }
    }

    pub(super) fn keyboard_moving(&mut self, motion: KeyboardMotion) {
        let is_driven = motion.start.is_none();
        let from = match &self.keyboard.moving {
            Some(MovingKeyboard::Sliding(slide)) if !(slide.is_driven && is_driven) => motion.from,
            Some(moving) => moving.height_at(self.keyboard.drawn_for),
            None => motion.from,
        };
        self.keyboard.refresh_period = RefreshPeriod::new(motion.refresh_period);
        let Some(to) = motion.to else {
            let drag = self.keyboard.drag.as_ref();
            self.keyboard.moving = Some(MovingKeyboard::Held(HeldKeyboard {
                whole: motion.from,
                height: drag.map_or(from, KeyboardDrag::height),
                drawn: from,
                min_inset: motion.min_inset,
            }));
            return self.request_next_frame();
        };
        if is_driven {
            self.keyboard.drawn_for = Instant::now();
        }
        if let Some([_, _, _, bottom]) = &mut self.place.insets {
            *bottom = to.max(motion.min_inset);
        }
        let speed = self.keyboard.thrown_at.take().unwrap_or(0.0);
        let (duration, curve) = if is_driven && from == to {
            (Duration::ZERO, Vec::new())
        } else if speed > 0.0 {
            slow_down(to - from, speed, motion.duration)
        } else {
            (motion.duration, motion.curve)
        };
        self.keyboard.moving = Some(MovingKeyboard::Sliding(KeyboardAnimation {
            from,
            to,
            min_inset: motion.min_inset,
            start: motion.start.unwrap_or(self.keyboard.drawn_for),
            duration,
            curve,
            is_driven,
        }));
        self.request_next_frame();
    }

    pub(super) fn set_held_height(&mut self, height: i32) {
        if let Some(MovingKeyboard::Held(held)) = &mut self.keyboard.moving
            && held.height != height
        {
            held.height = height;
            self.request_frame();
        }
    }

    pub(super) fn finish_keyboard(&mut self) {
        let end = match self.keyboard.moving.take() {
            Some(MovingKeyboard::Held(held)) => held.whole,
            Some(MovingKeyboard::Sliding(slide)) if slide.is_driven => slide.to,
            _ => return,
        };
        self.keyboard.drag = None;
        self.bridge.move_keyboard(end, 1.0, true);
    }
}

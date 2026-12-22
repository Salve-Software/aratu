//! Moves the content along with the soft keyboard.

use std::time::Instant;

use aratu_android::KeyboardMotion;

use super::Runner;
use super::painter::state::KeyboardSync;
use crate::App;
use crate::keyboard_animation::KeyboardAnimation;

const MAX_KEYBOARD_STEP: u32 = 3;
const MAX_FRAMES_AHEAD: u32 = 3;

impl<A: App> Runner<A> {
    pub(super) fn draw_for_refresh(&mut self, refresh: Instant) {
        let Some(mut slide) = self.keyboard.take() else {
            self.drawn_for = refresh;
            self.painter.begin_refresh(refresh, KeyboardSync::None);
            return self.draw();
        };
        if self.painter.is_behind() {
            self.keyboard = Some(slide);
            return self.request_frame();
        }
        let with = match slide.is_driven {
            true => {
                let sets_off = self.drawn_for == slide.start;
                let most = self.refresh * if sets_off { 1 } else { MAX_KEYBOARD_STEP };
                let since = refresh.saturating_duration_since(self.drawn_for);
                slide.delay(since.saturating_sub(most));
                self.drawn_for = refresh;
                self.drive_keyboard(&slide)
            }
            false => {
                let whole =
                    self.painter.frame_latency().as_nanos() / self.refresh.as_nanos().max(1);
                let ahead = 1 + u32::try_from(whole)
                    .unwrap_or(MAX_FRAMES_AHEAD)
                    .min(MAX_FRAMES_AHEAD);
                self.drawn_for = refresh + self.refresh * ahead;
                KeyboardSync::Observed(self.drawn_for - self.refresh / 2)
            }
        };
        let over = slide.is_over(self.drawn_for);
        self.keyboard = Some(slide);
        self.painter.begin_refresh(refresh, with);
        self.draw();
        self.painter.flush_keyboard();
        match over {
            true => self.keyboard = None,
            false => self.request_frame(),
        }
    }

    fn drive_keyboard(&self, slide: &KeyboardAnimation) -> KeyboardSync {
        let Some(bridge) = self.bridge.clone() else {
            return KeyboardSync::None;
        };
        let when = self.drawn_for;
        let (covered, part, over) = (
            slide.height_at(when),
            slide.progress(when),
            slide.is_over(when),
        );
        KeyboardSync::Driven {
            refresh: self.refresh,
            moves: Box::new(move || bridge.move_keyboard(covered, part, over)),
        }
    }

    pub(super) fn start_keyboard_animation(&mut self, motion: KeyboardMotion) {
        let is_driven = motion.start.is_none();
        let from = match &self.keyboard {
            Some(running) if running.is_driven && is_driven => running.height_at(self.drawn_for),
            _ => motion.from,
        };
        let to = motion.to.unwrap_or(from);
        if is_driven {
            self.drawn_for = Instant::now();
        }
        self.refresh = motion.refresh_period;
        if let Some([_, _, _, bottom]) = &mut self.insets {
            *bottom = to.max(motion.min_inset);
        }
        self.keyboard = Some(KeyboardAnimation {
            from,
            to,
            min_inset: motion.min_inset,
            start: motion.start.unwrap_or(self.drawn_for),
            duration: motion.duration,
            curve: motion.curve,
            is_driven,
        });
        self.request_frame();
    }
}

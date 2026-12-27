//! An app that sleeps while the compositor plays what moves, as on a phone.

use std::time::Duration;

use aratu_scene::Scene;

use super::{FRAME_SECONDS, Headless};
use crate::host::{baking, gestures, scrolling, wishes};
use crate::{animation, clock, timer};

const ROUNDING: f64 = 1e-6;

impl Headless {
    // Calls the app only when it asked to be, or to draw a frame.
    pub(crate) fn play(&mut self, seconds: f64) {
        let end = self.clock + seconds;
        loop {
            let wait = Self::until_the_next_call();
            let passed = wait.min(end - self.clock);
            self.clock += passed;
            clock::set_override(Some(self.epoch + Duration::from_secs_f64(self.clock)));
            if wait > passed + ROUNDING {
                return;
            }
            baking::update_signals(clock::now());
            gestures::fire_long_presses(self.clock);
            timer::run_due(clock::now());
            scrolling::advance_inertia(wait as f32, None);
            animation::advance_frame(wait as f32);
            self.flush();
            baking::bake(&mut self.scene);
        }
    }

    fn until_the_next_call() -> f64 {
        let wishes = wishes::wishes();
        if wishes.needs_frame || animation::needs_frames() {
            return FRAME_SECONDS;
        }
        let calls = [
            wishes.next_call,
            wishes.sharpen_at,
            animation::next_wake(),
            timer::next(),
        ];
        let next = calls.into_iter().flatten().min();
        let wait = next.map(|next| next.saturating_duration_since(clock::now()));
        wait.map_or(f64::INFINITY, |wait| wait.as_secs_f64().max(FRAME_SECONDS))
    }

    pub(crate) fn end_call(&mut self) {
        self.flush();
    }

    // As a finger does.
    pub(crate) fn take_back(&mut self) {
        baking::update_signals(clock::now());
        baking::unbake();
        self.flush();
    }

    pub(crate) fn see_played<Seen>(&mut self, see: impl FnOnce(&Scene) -> Seen) -> Option<Seen> {
        self.flush();
        baking::bake_at_once(&mut self.scene);
        let seen = baking::is_baked().then(|| see(&self.scene));
        baking::unbake();
        self.lay_out();
        seen
    }
}

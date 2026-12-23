//! Asks the display for its highest rate while something moves.

use std::time::{Duration, Instant};

use aratu_android::Window;

const HELD_FOR: Duration = Duration::from_millis(500);
const CHOSEN_BY_SYSTEM: f32 = 0.0;

// Many phones show an app at 60 Hz until it asks for more, whatever their display can do. A window
// that keeps asking keeps the display fast with nothing to show, so it stops when it is still.
#[derive(Default)]
pub(super) struct FrameRate {
    window: Option<Window>,
    highest: f32,
    held_until: Option<Instant>,
}

impl FrameRate {
    pub(super) fn of(window: Window, highest: f32) -> Self {
        Self {
            window: Some(window),
            highest,
            held_until: None,
        }
    }

    pub(super) fn hold(&mut self) {
        let until = Instant::now() + HELD_FOR;
        if self.held_until.replace(until).is_none() {
            self.ask_for(self.highest);
        }
    }

    pub(super) fn time_held(&self) -> Option<Duration> {
        let until = self.held_until?;
        Some(until.saturating_duration_since(Instant::now()))
    }

    pub(super) fn release_when_still(&mut self) {
        let is_over = |until: &mut Instant| *until <= Instant::now();
        if self.held_until.take_if(is_over).is_some() {
            self.ask_for(CHOSEN_BY_SYSTEM);
        }
    }

    fn ask_for(&self, rate: f32) {
        if let Some(window) = &self.window {
            window.set_frame_rate(rate);
        }
    }
}

//! Whether the processor keeps up with a screen, by how long its last frames took to draw.

use std::time::{Duration, Instant};

// Half of a frame at 120 Hz: the thread of the app needs a part of it too.
const HEAVY_FRAME: Duration = Duration::from_millis(4);
const HEAVY_WEIGHT: u32 = 4;
const HEAVY_FRAMES_TOO_MANY: u32 = 4;
const SHORTEST_REST: Duration = Duration::from_secs(2);
const LONGEST_REST: Duration = Duration::from_mins(1);
const SOON: Duration = Duration::from_secs(20);

pub(super) struct Load {
    weight: u32,
    rest_needed: Duration,
    came_back_at: Option<Instant>,
}

impl Default for Load {
    fn default() -> Self {
        Self {
            weight: 0,
            rest_needed: SHORTEST_REST,
            came_back_at: None,
        }
    }
}

impl Load {
    pub(super) fn add(&mut self, took: Duration) {
        if took < HEAVY_FRAME {
            self.weight = self.weight.saturating_sub(1);
            return;
        }
        self.weight += HEAVY_WEIGHT;
        if self.is_too_much() && self.came_back_at.take().is_some_and(is_soon) {
            self.rest_needed = (self.rest_needed * 2).min(LONGEST_REST);
        }
    }

    pub(super) fn is_too_much(&self) -> bool {
        self.weight >= HEAVY_FRAMES_TOO_MANY * HEAVY_WEIGHT
    }

    // It doubles for a screen that was too much again soon after a rest.
    pub(super) fn rest_needed(&self) -> Duration {
        self.rest_needed
    }

    pub(super) fn came_back(&mut self) {
        self.weight = 0;
        self.came_back_at = Some(Instant::now());
    }
}

fn is_soon(at: Instant) -> bool {
    at.elapsed() < SOON
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAVY: Duration = Duration::from_millis(9);
    const LIGHT: Duration = Duration::from_micros(200);

    #[test]
    fn a_screen_that_comes_in_is_not_too_much_and_one_that_goes_on_is() {
        let mut load = Load::default();
        for took in [HEAVY, HEAVY, LIGHT, LIGHT, LIGHT, HEAVY] {
            load.add(took);
            assert!(!load.is_too_much());
        }
        load.add(HEAVY);
        load.add(HEAVY);
        assert!(load.is_too_much());
    }

    #[test]
    fn a_screen_that_is_too_much_again_soon_has_to_rest_for_longer() {
        let mut load = Load::default();
        let mut rests = Vec::new();
        for _ in 0..8 {
            (0..HEAVY_FRAMES_TOO_MANY).for_each(|_| load.add(HEAVY));
            rests.push(load.rest_needed().as_secs());
            load.came_back();
        }
        assert_eq!(rests, [2, 4, 8, 16, 32, 60, 60, 60]);
    }
}

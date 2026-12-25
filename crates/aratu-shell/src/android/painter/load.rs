//! Whether the processor keeps up with a screen, by how long its last frames took to draw, and what
//! another thread draws ahead of them.

use std::time::{Duration, Instant};

// Half of a frame at 120 Hz: the thread of the app needs a part of it too.
const HEAVY_FRAME: Duration = Duration::from_millis(4);
const HEAVY_WEIGHT: u32 = 4;
const HEAVY_WEIGHT_IN_NEW_BUFFERS: u32 = 1;
const HEAVY_FRAMES_TOO_MANY: u32 = 4;
const IN_A_ROW: Duration = Duration::from_millis(100);
// About what Vulkan takes of the processor for as many frames, and more tiles than a page has ahead.
const SHARE_FOR_DRAWING_AHEAD: u32 = 16;
const HEAVY_TILES_TOO_MANY: u32 = 6;
const SHORTEST_REST: Duration = Duration::from_secs(2);
const LONGEST_REST: Duration = Duration::from_mins(1);
const SOON: Duration = Duration::from_secs(20);

pub(super) struct Load {
    weight: u32,
    last_frame: Option<Instant>,
    heavy_tiles: u32,
    last_tile: Option<Instant>,
    rest_needed: Duration,
    came_back_at: Option<Instant>,
}

impl Default for Load {
    fn default() -> Self {
        Self {
            weight: 0,
            last_frame: None,
            heavy_tiles: 0,
            last_tile: None,
            rest_needed: SHORTEST_REST,
            came_back_at: None,
        }
    }
}

impl Load {
    pub(super) fn add(&mut self, began: Instant, took: Duration, is_in_new_buffers: bool) {
        let before = self.last_frame.replace(began);
        if before.is_none_or(|before| began.duration_since(before) > IN_A_ROW) {
            self.weight = 0;
        }
        if took < HEAVY_FRAME {
            self.weight = self.weight.saturating_sub(1);
            return;
        }
        self.weight += if is_in_new_buffers {
            HEAVY_WEIGHT_IN_NEW_BUFFERS
        } else {
            HEAVY_WEIGHT
        };
        self.rest_for_longer_if_soon();
    }

    pub(super) fn add_tile_ahead(&mut self, now: Instant, took: Duration) {
        let before = self.last_tile.replace(now);
        let is_heavy = before.is_some_and(|before| {
            let apart = now.duration_since(before);
            took * SHARE_FOR_DRAWING_AHEAD > apart
        });
        self.heavy_tiles = if is_heavy { self.heavy_tiles + 1 } else { 0 };
        self.rest_for_longer_if_soon();
    }

    fn rest_for_longer_if_soon(&mut self) {
        if self.is_too_much() && self.came_back_at.take().is_some_and(is_soon) {
            self.rest_needed = (self.rest_needed * 2).min(LONGEST_REST);
        }
    }

    pub(super) fn is_too_much(&self) -> bool {
        self.weight >= HEAVY_FRAMES_TOO_MANY * HEAVY_WEIGHT
            || self.heavy_tiles >= HEAVY_TILES_TOO_MANY
    }

    pub(super) fn rest_needed(&self) -> Duration {
        self.rest_needed
    }

    pub(super) fn came_back(&mut self) {
        (self.weight, self.heavy_tiles) = (0, 0);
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
    const REFRESH: Duration = Duration::from_millis(16);

    fn draw(load: &mut Load, frames: &[Duration], apart: Duration) {
        for took in frames {
            let began = load
                .last_frame
                .map_or_else(Instant::now, |before| before + apart);
            load.add(began, *took, false);
        }
    }

    #[test]
    fn a_screen_that_comes_in_is_not_too_much_and_one_that_goes_on_is() {
        let mut load = Load::default();
        for took in [HEAVY, HEAVY, LIGHT, LIGHT, LIGHT, HEAVY] {
            draw(&mut load, &[took], REFRESH);
            assert!(!load.is_too_much());
        }
        draw(&mut load, &[HEAVY; 2], REFRESH);
        assert!(load.is_too_much());
    }

    #[test]
    fn frames_in_new_buffers_are_too_much_only_if_they_go_on() {
        let mut load = Load::default();
        let start = Instant::now();
        let mut add = |frame: u32, took, is_in_new_buffers| {
            load.add(start + REFRESH * frame, took, is_in_new_buffers);
            load.is_too_much()
        };
        assert!(!(0..6).any(|frame| add(frame, HEAVY, true)));
        assert!(!(6..9).any(|frame| add(frame, LIGHT, false)));
        assert!(!(9..12).any(|frame| add(frame, HEAVY, true)));
        assert!(!add(12, HEAVY, false), "the first that needed no new one");
        assert!((13..30).any(|frame| add(frame, HEAVY, true)));
    }

    fn add_tiles(load: &mut Load, tiles: u32, took: Duration, apart: Duration) {
        for _ in 0..tiles {
            let now = load
                .last_tile
                .map_or_else(Instant::now, |last| last + apart);
            load.add_tile_ahead(now, took);
        }
    }

    #[test]
    fn a_list_that_is_thrown_is_too_much_if_its_tiles_take_long() {
        let is_too_much = |millis, tiles| {
            let mut load = Load::default();
            let took = Duration::from_millis(millis);
            add_tiles(&mut load, tiles, took, Duration::from_millis(50));
            load.is_too_much()
        };
        assert!(!is_too_much(3, 10_000));
        assert!(!is_too_much(6, 6), "it may end there");
        assert!(is_too_much(6, 7));
    }

    #[test]
    fn a_page_that_opens_draws_ahead_as_much_as_it_needs() {
        let mut load = Load::default();
        let took = Duration::from_millis(10);
        for _ in 0..100 {
            add_tiles(&mut load, 1, took, Duration::from_millis(400));
            add_tiles(&mut load, 4, took, took);
            assert!(!load.is_too_much());
        }
    }

    #[test]
    fn screens_that_come_one_by_one_are_never_too_much() {
        let mut load = Load::default();
        for _ in 0..20 {
            draw(&mut load, &[HEAVY], Duration::from_millis(400));
            assert!(!load.is_too_much());
        }
    }

    #[test]
    fn a_screen_that_is_too_much_again_soon_has_to_rest_for_longer() {
        let mut load = Load::default();
        let mut rests = Vec::new();
        for _ in 0..8 {
            draw(&mut load, &[HEAVY; HEAVY_FRAMES_TOO_MANY as usize], REFRESH);
            rests.push(load.rest_needed().as_secs());
            load.came_back();
        }
        assert_eq!(rests, [2, 4, 8, 16, 32, 60, 60, 60]);
        let mut load = Load::default();
        load.came_back();
        add_tiles(&mut load, HEAVY_TILES_TOO_MANY + 1, HEAVY, HEAVY);
        assert_eq!(load.rest_needed().as_secs(), 4);
    }
}

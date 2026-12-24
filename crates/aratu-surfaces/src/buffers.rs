//! How large the buffers of tiles are, and those that are kept for later.

use std::ops::Range;

use aratu_raster::Area;

// Buffers have sides of whole steps, so that one can be used again after what it shows grows.
const SIDE_STEP: i32 = 64;
const MOST_SPARE_TILES: u64 = 3;

pub(crate) struct SpareBuffers<B> {
    buffers: Vec<([u32; 2], B)>,
    most_pixels: u64,
}

impl<B> Default for SpareBuffers<B> {
    fn default() -> Self {
        Self {
            buffers: Vec::new(),
            most_pixels: 0,
        }
    }
}

impl<B> SpareBuffers<B> {
    pub(crate) fn clear(&mut self) {
        self.buffers = Vec::new();
    }

    pub(crate) fn make_room(&mut self, largest_tile: [u32; 2]) {
        self.most_pixels = MOST_SPARE_TILES * pixels_of(largest_tile);
    }

    pub(crate) fn stock(&mut self, size: [u32; 2], buffer: B) {
        self.buffers.push((size, buffer));
    }

    pub(crate) fn put(&mut self, size: [u32; 2], buffer: B) {
        self.stock(size, buffer);
        let sizes = self.buffers.iter().map(|(size, _)| pixels_of(*size));
        let mut pixels: u64 = sizes.sum();
        while pixels > self.most_pixels {
            let (oldest, _) = self.buffers.remove(0);
            pixels -= pixels_of(oldest);
        }
    }

    pub(crate) fn take(&mut self, size: [u32; 2], is_free: impl Fn(&B) -> bool) -> Option<B> {
        let fits = |(own, buffer): &([u32; 2], B)| *own == size && is_free(buffer);
        let at = self.buffers.iter().position(fits)?;
        Some(self.buffers.swap_remove(at).1)
    }
}

fn pixels_of([width, height]: [u32; 2]) -> u64 {
    u64::from(width) * u64::from(height)
}

pub(crate) fn pixels_in(area: &Area) -> u64 {
    pixels_of(area.size())
}

pub(crate) fn fitted(content: &Area, cell: &Area) -> Area {
    let [left, top] = cell.origin();
    let grown = |from: i32, start: i32, end: i32| {
        let steps = |side: i32| (side - from).div_euclid(SIDE_STEP) * SIDE_STEP + from;
        steps(start)..steps(end + SIDE_STEP - 1)
    };
    let area = Area {
        across: grown(left, content.across.start, content.across.end),
        down: grown(top, content.down.start, content.down.end),
    };
    area.within(cell)
}

pub(crate) fn has_room(area: &Area, content: &Area, cell: &Area) -> bool {
    area.has(content) && pixels_in(area) <= 2 * pixels_in(&fitted(content, cell))
}

// What grows is likely to go on, so a new buffer for it has room on the same sides. It is no more
// than twice as large as it has to be, or `has_room` would send it back.
pub(crate) fn fitted_with_room(content: &Area, before: &Area, cell: &Area) -> Area {
    let least = fitted(content, cell);
    let grows = [
        growth(&content.across, &before.across),
        growth(&content.down, &before.down),
    ];
    let [grows_across, grows_down] = grows.map(|sides| sides.contains(&true));
    let share = if grows_across && grows_down { 0.4 } else { 1.0 };
    let [across, down] = grows;
    let area = Area {
        across: stretched(&least.across, across, share),
        down: stretched(&least.down, down, share),
    };
    area.within(cell)
}

fn growth(now: &Range<i32>, before: &Range<i32>) -> [bool; 2] {
    [now.start < before.start, now.end > before.end]
}

fn stretched(side: &Range<i32>, [at_start, at_end]: [bool; 2], share: f32) -> Range<i32> {
    let ways = i32::from(at_start) + i32::from(at_end);
    let room = (side.len() as f32 * share) as i32 / ways.max(1);
    let room = room / SIDE_STEP * SIDE_STEP;
    side.start - room * i32::from(at_start)..side.end + room * i32::from(at_end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Area = Area {
        across: 0..1080,
        down: 640..1280,
    };

    fn area(across: Range<i32>, down: Range<i32>) -> Area {
        Area { across, down }
    }

    #[test]
    fn a_new_buffer_for_what_grows_has_room_on_the_same_side() {
        let (before, now) = (area(0..1080, 1090..1280), area(0..1080, 1080..1280));
        assert_eq!(fitted(&before, &CELL), area(0..1080, 1088..1280));
        let next = fitted_with_room(&now, &before, &CELL);
        assert_eq!(
            next,
            area(0..1080, 768..1280),
            "256 rows, and as many again"
        );
        let (before, now) = (area(0..1080, 770..1280), area(0..1080, 760..1280));
        assert_eq!(fitted_with_room(&now, &before, &CELL), CELL);
    }

    #[test]
    fn a_new_buffer_for_what_gets_smaller_has_no_room() {
        let (before, now) = (area(0..1080, 700..1280), area(0..1080, 1100..1280));
        assert_eq!(fitted_with_room(&now, &before, &CELL), fitted(&now, &CELL));
    }

    #[test]
    fn a_picture_that_grows_on_all_sides_is_never_given_more_than_it_may_keep() {
        let mut content = area(500..510, 900..910);
        let mut held = fitted(&content, &CELL);
        let (mut sizes, mut without_room) = (1, 1);
        for step in 1..=250 {
            let grown = area(500 - 2 * step..510 + 2 * step, 900 - step..910 + step);
            without_room += u32::from(fitted(&grown, &CELL) != fitted(&content, &CELL));
            if !has_room(&held, &grown, &CELL) {
                held = fitted_with_room(&grown, &content, &CELL);
                sizes += 1;
                assert!(has_room(&held, &grown, &CELL), "{grown:?} in {held:?}");
            }
            content = grown;
        }
        assert!(2 * sizes <= without_room, "{sizes} of {without_room}");
    }
}

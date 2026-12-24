//! How large the buffers of tiles are, and those that are kept for later.

use aratu_raster::Area;

// Buffers have sides of whole steps, so that one can be used again after what it shows grows.
const SIDE_STEP: i32 = 64;
const MOST_SPARE_BUFFERS: usize = 3;

pub(crate) struct SpareBuffers<B>(Vec<([u32; 2], B)>);

impl<B> Default for SpareBuffers<B> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<B> SpareBuffers<B> {
    pub(crate) fn clear(&mut self) {
        self.0 = Vec::new();
    }

    pub(crate) fn stock(&mut self, size: [u32; 2], buffer: B) {
        self.0.push((size, buffer));
    }

    pub(crate) fn put(&mut self, size: [u32; 2], buffer: B) {
        if self.0.len() >= MOST_SPARE_BUFFERS {
            self.0.remove(0);
        }
        self.0.push((size, buffer));
    }

    pub(crate) fn take(&mut self, size: [u32; 2], is_free: impl Fn(&B) -> bool) -> Option<B> {
        let fits = |(own, buffer): &([u32; 2], B)| *own == size && is_free(buffer);
        let at = self.0.iter().position(fits)?;
        Some(self.0.swap_remove(at).1)
    }
}

pub(crate) fn pixels_in(area: &Area) -> u64 {
    let [width, height] = area.size().map(u64::from);
    width * height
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
    content.within(area) == *content && pixels_in(area) <= 2 * pixels_in(&fitted(content, cell))
}

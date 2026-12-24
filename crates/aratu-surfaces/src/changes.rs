//! What a message changed: as rectangles of layers, and as areas of a group to draw again.

use std::ops::Range;

use aratu_raster::Area;
use aratu_scene::Rect;

use crate::buffers::pixels_in;

// Rows of text this close, in pixels, are drawn again as one area.
const LARGEST_GAP: i32 = 32;

#[derive(Default)]
pub(crate) struct Changes {
    rects: Vec<Rect>,
    layers: Vec<(u32, Range<usize>)>,
}

impl Changes {
    pub(crate) fn clear(&mut self) {
        self.rects.clear();
        self.layers.clear();
    }

    pub(crate) fn push(&mut self, layer: u32, rect: Rect) {
        self.rects.push(rect);
        let end = self.rects.len();
        match self.layers.last_mut() {
            Some((last, rects)) if *last == layer => rects.end = end,
            _ => self.layers.push((layer, end - 1..end)),
        }
    }

    pub(crate) fn layers(&self) -> impl Iterator<Item = u32> {
        self.layers.iter().map(|(layer, _)| *layer)
    }

    pub(crate) fn by_layer(&self) -> impl Iterator<Item = (u32, &[Rect])> {
        let parts = self.layers.iter();
        parts.map(|(layer, rects)| (*layer, &self.rects[rects.clone()]))
    }

    pub(crate) fn of(&self, layer: u32) -> impl Iterator<Item = Rect> {
        let own = self.by_layer().filter(move |(other, _)| *other == layer);
        own.flat_map(|(_, rects)| rects.iter().copied())
    }
}

#[derive(Default)]
pub(crate) struct Damage(Vec<Area>);

impl Damage {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn add(&mut self, area: &Area) {
        if area.is_empty() {
            return;
        }
        let is_near = |other: &&mut Area| {
            other.down.start <= area.down.end + LARGEST_GAP
                && area.down.start <= other.down.end + LARGEST_GAP
        };
        match self.0.iter_mut().find(is_near) {
            Some(near) => *near = near.around(area),
            None => self.0.push(area.clone()),
        }
    }

    pub(crate) fn pixels(&self) -> u64 {
        self.0.iter().map(pixels_in).sum()
    }

    pub(crate) fn within(&self, cell: &Area) -> Area {
        let parts = self.0.iter().map(|area| area.within(cell));
        parts.fold(Area::EMPTY, |all, part| all.around(&part))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_that_leaves_and_one_that_comes_are_two_areas() {
        let mut damage = Damage::default();
        for y in [0, 20, 900, 940] {
            damage.add(&Area::new([10, y], [50, 30]));
        }
        let first = Area::new([0, 0], [200, 400]);
        assert_eq!(damage.within(&first), Area::new([10, 0], [50, 50]));
        let between = Area::new([0, 400], [200, 400]);
        assert!(damage.within(&between).is_empty());
        let last = Area::new([0, 800], [200, 400]);
        assert_eq!(damage.within(&last), Area::new([10, 900], [50, 70]));
    }

    #[test]
    fn the_changes_of_a_layer_are_found_also_when_told_in_turns() {
        let mut changes = Changes::default();
        let rects = [1.0, 2.0, 3.0].map(|side| Rect::new(0.0, 0.0, side, side));
        changes.push(4, rects[0]);
        changes.push(7, rects[1]);
        changes.push(4, rects[2]);
        assert!(changes.of(4).eq([rects[0], rects[2]]));
        assert!(changes.of(7).eq([rects[1]]));
        assert_eq!(changes.of(5).count(), 0);
        changes.clear();
        assert_eq!(changes.layers().count(), 0);
    }
}

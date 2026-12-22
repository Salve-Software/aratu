//! The parts of the window where touches go to native views.

use aratu_scene::{HitArea, Rect};

#[derive(Debug, Default)]
pub(crate) struct TouchRegion {
    told: Vec<(u32, HitArea)>,
    last: Vec<(u32, HitArea)>,
}

impl TouchRegion {
    pub(crate) fn update(
        &mut self,
        now: Vec<(u32, HitArea)>,
        still: bool,
    ) -> Option<&[(u32, HitArea)]> {
        let holds = still || now == self.last;
        self.last = now;
        if self.last == self.told || (self.told.is_empty() && !holds) {
            return None;
        }
        self.told.clear();
        if holds {
            self.told.extend_from_slice(&self.last);
        }
        Some(&self.told)
    }
}

pub(crate) fn inner_pixels(rect: Rect, scale: f32) -> [i32; 4] {
    let Rect { x, y, w, h } = rect;
    let [left, top] = [x, y].map(|side| (side * scale).ceil() as i32);
    let [right, bottom] = [x + w, y + h].map(|side| (side * scale).floor() as i32);
    [left, top, right.max(left), bottom.max(top)]
}

pub(crate) fn outer_pixels(rect: Rect, scale: f32) -> [i32; 4] {
    let Rect { x, y, w, h } = rect;
    let [left, top] = [x, y].map(|side| (side * scale).floor() as i32);
    let [right, bottom] = [x + w, y + h].map(|side| (side * scale).ceil() as i32);
    [left, top, right, bottom]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: f32) -> Vec<(u32, HitArea)> {
        let reach = HitArea {
            rect: Rect::new(0.0, y, 100.0, 100.0),
            excluded: vec![],
        };
        vec![(0, reach)]
    }

    #[test]
    fn a_window_leaves_nothing_to_a_guest_that_moves_until_it_holds_still() {
        let mut openings = TouchRegion::default();
        assert_eq!(openings.update(at(0.0), false), None, "it may move yet");
        assert_eq!(openings.update(at(0.0), false), Some(&at(0.0)[..]));
        assert_eq!(openings.update(at(0.0), true), None, "told already");
        assert_eq!(openings.update(at(10.0), false), Some(&[][..]), "it goes");
        assert_eq!(openings.update(at(20.0), false), None);
        assert_eq!(openings.update(at(30.0), true), Some(&at(30.0)[..]));
        assert_eq!(openings.update(vec![], true), Some(&[][..]), "it left");
        assert_eq!(openings.update(vec![], true), None);
    }

    #[test]
    fn a_guest_has_the_pixels_that_are_all_its_own() {
        let rect = Rect::new(0.4, 1.0, 10.0, 2.25);
        assert_eq!(inner_pixels(rect, 2.0), [1, 2, 20, 6]);
        assert_eq!(outer_pixels(rect, 2.0), [0, 2, 21, 7]);
        assert_eq!(
            inner_pixels(Rect::new(0.3, 0.3, 0.2, 0.2), 1.0),
            [1, 1, 1, 1]
        );
    }
}

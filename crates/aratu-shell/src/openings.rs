//! Which parts of a window a system that hands touches by itself leaves to the views under it.

use aratu_scene::{HitArea, Rect};

/// What was told of where guests are reached: all is the window's from when one of them, or what is
/// over it, begins to move until that is over.
#[derive(Debug, Default)]
pub(crate) struct Openings {
    told: Vec<(u32, HitArea)>,
    last: Vec<(u32, HitArea)>,
}

impl Openings {
    /// Takes in where guests are reached in a frame, the last for now if `still`, and gives what the
    /// system has to be told, if anything.
    pub(crate) fn follow(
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

/// The sides of the whole pixels that are all in a rectangle.
pub(crate) fn inside(rect: Rect, scale: f32) -> [i32; 4] {
    let Rect { x, y, w, h } = rect;
    let [left, top] = [x, y].map(|side| (side * scale).ceil() as i32);
    let [right, bottom] = [x + w, y + h].map(|side| (side * scale).floor() as i32);
    [left, top, right.max(left), bottom.max(top)]
}

/// The sides of the whole pixels that have some of a rectangle in them.
pub(crate) fn around(rect: Rect, scale: f32) -> [i32; 4] {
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
        let mut openings = Openings::default();
        assert_eq!(openings.follow(at(0.0), false), None, "it may move yet");
        assert_eq!(openings.follow(at(0.0), false), Some(&at(0.0)[..]));
        assert_eq!(openings.follow(at(0.0), true), None, "told already");
        assert_eq!(openings.follow(at(10.0), false), Some(&[][..]), "it goes");
        assert_eq!(openings.follow(at(20.0), false), None);
        assert_eq!(openings.follow(at(30.0), true), Some(&at(30.0)[..]));
        assert_eq!(openings.follow(vec![], true), Some(&[][..]), "it left");
        assert_eq!(openings.follow(vec![], true), None);
    }

    #[test]
    fn a_guest_has_the_pixels_that_are_all_its_own() {
        let rect = Rect::new(0.4, 1.0, 10.0, 2.25);
        assert_eq!(inside(rect, 2.0), [1, 2, 20, 6]);
        assert_eq!(around(rect, 2.0), [0, 2, 21, 7]);
        assert_eq!(inside(Rect::new(0.3, 0.3, 0.2, 0.2), 1.0), [1, 1, 1, 1]);
    }
}

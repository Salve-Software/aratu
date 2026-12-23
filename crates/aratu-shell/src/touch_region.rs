//! The parts of the window where touches go to native views.

use aratu_scene::{HitArea, Rect};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TouchArea {
    pub(crate) view: u32,
    pub(crate) area: HitArea,
    pub(crate) app_drags: [bool; 4],
}

#[derive(Debug, Default)]
pub(crate) struct TouchRegion {
    applied: Vec<TouchArea>,
    latest: Vec<TouchArea>,
}

impl TouchRegion {
    pub(crate) fn update(&mut self, areas: Vec<TouchArea>, is_idle: bool) -> Option<&[TouchArea]> {
        let is_stable = is_idle || areas == self.latest;
        self.latest = areas;
        if self.latest == self.applied || (self.applied.is_empty() && !is_stable) {
            return None;
        }
        self.applied.clear();
        if is_stable {
            self.applied.extend_from_slice(&self.latest);
        }
        Some(&self.applied)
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

    fn at(y: f32) -> Vec<TouchArea> {
        let area = HitArea {
            rect: Rect::new(0.0, y, 100.0, 100.0),
            excluded: vec![],
        };
        vec![TouchArea {
            view: 0,
            area,
            app_drags: [false; 4],
        }]
    }

    fn in_a_scroll(y: f32) -> Vec<TouchArea> {
        let mut areas = at(y);
        areas[0].app_drags = [false, false, true, true];
        areas
    }

    #[test]
    fn a_moving_native_view_gets_no_touches_until_it_stops() {
        let mut region = TouchRegion::default();
        assert_eq!(
            region.update(at(0.0), false),
            None,
            "it may still be moving"
        );
        assert_eq!(region.update(at(0.0), false), Some(&at(0.0)[..]));
        assert_eq!(region.update(at(0.0), true), None, "applied already");
        assert_eq!(region.update(at(10.0), false), Some(&[][..]), "it moves");
        assert_eq!(region.update(at(20.0), false), None);
        assert_eq!(region.update(at(30.0), true), Some(&at(30.0)[..]));
        assert_eq!(region.update(vec![], true), Some(&[][..]), "it left");
        assert_eq!(region.update(vec![], true), None);
    }

    #[test]
    fn what_starts_to_scroll_around_a_native_view_is_told() {
        let mut region = TouchRegion::default();
        region.update(at(0.0), true);
        let around = in_a_scroll(0.0);
        assert_eq!(region.update(in_a_scroll(0.0), true), Some(&around[..]));
        assert_eq!(region.update(in_a_scroll(0.0), true), None);
    }

    #[test]
    fn a_native_view_gets_only_the_pixels_it_covers_fully() {
        let rect = Rect::new(0.4, 1.0, 10.0, 2.25);
        assert_eq!(inner_pixels(rect, 2.0), [1, 2, 20, 6]);
        assert_eq!(outer_pixels(rect, 2.0), [0, 2, 21, 7]);
        assert_eq!(
            inner_pixels(Rect::new(0.3, 0.3, 0.2, 0.2), 1.0),
            [1, 1, 1, 1]
        );
    }
}

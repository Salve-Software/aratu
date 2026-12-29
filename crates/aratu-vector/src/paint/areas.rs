//! What changes in a picture, held by where it is, and joined into a few boxes.

use crate::bounds::{Bounds, intersection, pixels, union, whole_pixels};

const ACROSS: usize = 16;
const DOWN: usize = 8;
const CELLS: usize = ACROSS * DOWN;
const MOST: usize = 16;

// The halves of a picture, the halves of those, and so on to cells. A part is at an index, and its
// halves are at twice that and at the one after.
pub(super) struct Areas {
    whole: Bounds,
    size_of_a_cell: [f32; 2],
    changed: [Option<Bounds>; 2 * CELLS],
}

impl Areas {
    pub(super) fn new(whole: Bounds) -> Self {
        let count = [ACROSS, DOWN];
        let size = |side: usize| (whole[1][side] - whole[0][side]) / count[side] as f32;
        Self {
            whole,
            size_of_a_cell: [0, 1].map(|side| size(side).ceil()),
            changed: [None; 2 * CELLS],
        }
    }

    pub(super) fn add(&mut self, bounds: Bounds) {
        let Some(bounds) = intersection(whole_pixels(bounds), self.whole) else {
            return;
        };
        let cells = |side: usize| {
            let at = |end: f32| ((end - self.whole[0][side]) / self.size_of_a_cell[side]) as usize;
            at(bounds[0][side])..=at(bounds[1][side] - 1.0)
        };
        let across = cells(0);
        for down in cells(1) {
            for across in across.clone() {
                let part = intersection(bounds, self.cell([across, down]));
                let changed = &mut self.changed[index_of([across, down])];
                *changed = union_of([*changed, part]);
            }
        }
    }

    fn cell(&self, at: [usize; 2]) -> Bounds {
        let size = self.size_of_a_cell;
        let low = [0, 1].map(|side| self.whole[0][side] + at[side] as f32 * size[side]);
        [low, [low[0] + size[0], low[1] + size[1]]]
    }

    pub(super) fn join_into(mut self, mut pixels_for_a_box: f32, boxes: &mut Vec<Bounds>) {
        boxes.clear();
        for part in (1..CELLS).rev() {
            self.changed[part] = union_of([self.changed[2 * part], self.changed[2 * part + 1]]);
        }
        loop {
            self.add_boxes(1, pixels_for_a_box, boxes);
            if boxes.len() <= MOST {
                return;
            }
            boxes.clear();
            pixels_for_a_box *= 2.0;
        }
    }

    // Adds the box of a part, or those of its halves if they take less, and returns what they take.
    fn add_boxes(&self, part: usize, pixels_for_a_box: f32, boxes: &mut Vec<Bounds>) -> f32 {
        let Some(bounds) = self.changed[part] else {
            return 0.0;
        };
        let as_one = pixels(bounds) + pixels_for_a_box;
        if as_one <= 2.0 * pixels_for_a_box || part >= CELLS {
            boxes.push(bounds);
            return as_one;
        }
        let before = boxes.len();
        let halves = [2 * part, 2 * part + 1];
        let halves = halves.map(|half| self.add_boxes(half, pixels_for_a_box, boxes));
        let apart = halves[0] + halves[1];
        if apart < as_one {
            return apart;
        }
        boxes.truncate(before);
        boxes.push(bounds);
        as_one
    }
}

fn union_of(boxes: [Option<Bounds>; 2]) -> Option<Bounds> {
    boxes.into_iter().flatten().reduce(union)
}

fn index_of([across, down]: [usize; 2]) -> usize {
    let halves =
        (0..4).map(|bit| (across >> bit & 1) << (2 * bit) | (down >> bit & 1) << (2 * bit + 1));
    halves.fold(CELLS, |index, half| index | half)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(pixels_for_a_box: f32, changes: &[Bounds]) -> Vec<Bounds> {
        let mut areas = Areas::new([[10.0, 20.0], [810.0, 420.0]]);
        for bounds in changes {
            areas.add(*bounds);
        }
        let mut boxes = Vec::new();
        areas.join_into(pixels_for_a_box, &mut boxes);
        boxes.sort_by(|one, other| one[0].partial_cmp(&other[0]).expect("numbers"));
        boxes
    }

    #[test]
    fn a_box_that_goes_through_many_cells_stays_one() {
        for bounds in [
            [[10.0, 20.0], [810.0, 420.0]],
            [[15.0, 25.0], [16.0, 401.0]],
            [[333.0, 77.0], [702.0, 340.0]],
        ] {
            assert_eq!(joined(1.0, &[bounds]), [bounds]);
        }
        let past = [[-5.0, 400.5], [30.2, 900.0]];
        assert_eq!(joined(1.0, &[past]), [[[10.0, 400.0], [31.0, 420.0]]]);
        assert!(joined(1.0, &[[[900.0, 0.0], [950.0, 10.0]]]).is_empty());
    }

    #[test]
    fn boxes_are_joined_where_that_is_less_than_another_one() {
        let at = |x: f32, y: f32| [[x, y], [x + 10.0, y + 10.0]];
        let far = [at(20.0, 30.0), at(80.0, 30.0), at(700.0, 300.0)];
        assert_eq!(joined(499.0, &far), far);
        let two = [[[20.0, 30.0], [90.0, 40.0]], far[2]];
        assert_eq!(joined(500.0, &far), two);
    }

    #[test]
    fn many_boxes_are_joined_into_a_few_that_hold_them_all_and_share_no_pixel() {
        let changes = (0..90_u8).map(|at| {
            let low = [
                f32::from(at) * 8.7 + 12.0,
                f32::from(at.wrapping_mul(37)) + 40.0,
            ];
            [low, [low[0] + 5.0, low[1] + 9.0]]
        });
        let changes: Vec<Bounds> = changes.collect();
        let boxes = joined(1.0, &changes);
        assert!((2..=MOST).contains(&boxes.len()));
        for (at, one) in boxes.iter().enumerate() {
            let mut after = boxes[at + 1..].iter();
            assert!(after.all(|other| intersection(*one, *other).is_none()));
        }
        for bounds in changes {
            let parts = boxes
                .iter()
                .filter_map(|area| intersection(*area, whole_pixels(bounds)));
            let covered: f32 = parts.map(pixels).sum();
            assert!(
                covered >= pixels(whole_pixels(bounds)),
                "{bounds:?} in {boxes:?}"
            );
        }
    }
}

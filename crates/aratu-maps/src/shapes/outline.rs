//! The part of a line or an area that is in a cell of a drawing, in points from the middle of that.

use rustc_hash::FxHashMap;

use super::cells::{Cell, Cells};
use crate::look::Look;
use crate::mercator::Point;

const TOO_NEAR_TO_TELL: f64 = 0.4;
pub(super) const PAST_THE_EDGE: f64 = 2.0;

pub(super) type Spot = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub(super) low: Spot,
    pub(super) high: Spot,
}

#[derive(Debug, PartialEq)]
pub(super) struct Run {
    pub(super) spots: Vec<Spot>,
    pub(super) gone_before: f64,
}

struct Step {
    from: Spot,
    to: Spot,
    gone: f64,
    length: f64,
}

impl Frame {
    pub(super) fn around(spots: &[Spot], more: f64) -> Self {
        let end = |start: f64, further: fn(f64, f64) -> f64| {
            [0, 1].map(|axis| spots.iter().map(|spot| spot[axis]).fold(start, further))
        };
        let around = Self {
            low: end(f64::MAX, f64::min),
            high: end(f64::MIN, f64::max),
        };
        around.widened(more)
    }

    pub(super) fn widened(self, by: f64) -> Self {
        Self {
            low: self.low.map(|side| side - by),
            high: self.high.map(|side| side + by),
        }
    }

    fn has_side_with(self, one: Spot, other: Spot) -> bool {
        [0, 1].iter().any(|axis| {
            let sides = [self.low[*axis], self.high[*axis]];
            let is_on = |side: &f64| one[*axis] == *side && other[*axis] == *side;
            sides.iter().any(is_on)
        })
    }
}

fn on_screen(points: &[Point], look: Look) -> impl Iterator<Item = Spot> + '_ {
    let mut last = look.middle;
    points.iter().map(move |point| {
        last = point.nearest_to(last);
        look.on_screen(last)
    })
}

fn steps(points: &[Point], look: Look) -> impl Iterator<Item = Step> + '_ {
    let mut spots = on_screen(points, look);
    let (mut from, mut gone) = (spots.next().unwrap_or_default(), 0.0);
    spots.filter_map(move |to| {
        let length = (to[0] - from[0]).hypot(to[1] - from[1]);
        if length < TOO_NEAR_TO_TELL {
            return None;
        }
        let step = Step {
            from,
            to,
            gone,
            length,
        };
        (from, gone) = (to, gone + length);
        Some(step)
    })
}

impl Step {
    fn first_and_last_part_in(&self, frame: Frame) -> Option<[f64; 2]> {
        let (mut first, mut last) = (0.0_f64, 1.0_f64);
        for axis in [0, 1] {
            let way = self.to[axis] - self.from[axis];
            let sides = [frame.low[axis], frame.high[axis]].map(|side| side - self.from[axis]);
            if way == 0.0 {
                if sides[0] > 0.0 || sides[1] < 0.0 {
                    return None;
                }
                continue;
            }
            let [one, other] = sides.map(|side| side / way);
            (first, last) = (first.max(one.min(other)), last.min(one.max(other)));
        }
        (first < last).then_some([first, last])
    }

    fn at(&self, part: f64) -> Spot {
        if part >= 1.0 {
            return self.to;
        }
        [0, 1].map(|axis| self.from[axis] + part * (self.to[axis] - self.from[axis]))
    }
}

// Cut near each cell, as a place far away is rough in the numbers that are drawn with.
pub(super) fn line(
    points: &[Point],
    look: Look,
    reach: f64,
    cells: Cells,
) -> FxHashMap<Cell, Vec<Run>> {
    let mut by_cell: FxHashMap<Cell, Vec<Run>> = FxHashMap::default();
    for step in steps(points, look) {
        let around = Frame::around(&[step.from, step.to], reach);
        for cell in cells.that_touch(around).each() {
            let Some([first, last]) = step.first_and_last_part_in(cell.frame().widened(reach))
            else {
                continue;
            };
            let runs = by_cell.entry(cell).or_default();
            let ends_here = |run: &&mut Run| first == 0.0 && run.spots.last() == Some(&step.from);
            if let Some(run) = runs.last_mut().filter(ends_here) {
                run.spots.push(step.at(last));
            } else {
                runs.push(Run {
                    spots: vec![step.at(first), step.at(last)],
                    gone_before: step.gone + first * step.length,
                });
            }
        }
    }
    by_cell
}

// By I. E. Sutherland and G. W. Hodgman: one side of a frame after the other cuts an area.
fn cut(spots: &[Spot], axis: usize, frame: Frame) -> Vec<Spot> {
    let mut spots = spots.to_vec();
    for (side, sign) in [(frame.low[axis], -1.0), (frame.high[axis], 1.0)] {
        let past = |spot: Spot| sign * (spot[axis] - side);
        let mut kept = Vec::with_capacity(spots.len() + 2);
        let befores = spots.iter().cycle().skip(spots.len().saturating_sub(1));
        for (to, from) in spots.iter().zip(befores) {
            let (is_in, was_in) = (past(*to) <= 0.0, past(*from) <= 0.0);
            if is_in != was_in {
                let part = past(*from) / (past(*from) - past(*to));
                let mut spot = [0, 1].map(|axis| from[axis] + part * (to[axis] - from[axis]));
                spot[axis] = side;
                kept.push(spot);
            }
            if is_in {
                kept.push(*to);
            }
        }
        spots = kept;
    }
    spots
}

pub(super) fn area(points: &[Point], look: Look, cells: Cells) -> Vec<(Cell, Vec<Spot>)> {
    let whole: Vec<Spot> = on_screen(points, look).collect();
    let mut by_cell = Vec::new();
    for row in cells.rows() {
        let frame = row.frame();
        let in_row = cut(&cut(&whole, 1, frame), 0, frame);
        if in_row.len() < 3 {
            continue;
        }
        for cell in row.that_touch(Frame::around(&in_row, 0.0)).each() {
            let in_cell = cut(&in_row, 0, cell.frame().widened(PAST_THE_EDGE));
            if in_cell.len() > 2 {
                by_cell.push((cell, in_cell));
            }
        }
    }
    by_cell
}

pub(super) fn fills(spots: &[Spot], frame: Frame) -> bool {
    let nexts = spots.iter().cycle().skip(1);
    let mut steps = spots.iter().zip(nexts);
    if !steps
        .clone()
        .all(|(one, other)| frame.has_side_with(*one, *other))
    {
        return false;
    }
    let twice = steps
        .by_ref()
        .map(|(one, other)| one[0] * other[1] - other[0] * one[1]);
    let size: Spot = [0, 1].map(|axis| frame.high[axis] - frame.low[axis]);
    (twice.sum::<f64>().abs() / 2.0 - size[0] * size[1]).abs() < 1e-3
}

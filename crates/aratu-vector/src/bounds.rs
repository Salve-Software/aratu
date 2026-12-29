//! Boxes around points, given by their lowest and their highest corner.

use crate::Point;

/// The lowest corner and the highest one.
pub type Bounds = [Point; 2];

pub(crate) const EVERYWHERE: Bounds = [[f32::NEG_INFINITY; 2], [f32::INFINITY; 2]];

/// Returns the box around points; `None` without any.
pub fn around(points: impl IntoIterator<Item = Point>) -> Option<Bounds> {
    let mut points = points.into_iter();
    let first = points.next()?;
    Some(points.fold([first; 2], |bounds, point| union(bounds, [point; 2])))
}

pub fn union([low, high]: Bounds, [other_low, other_high]: Bounds) -> Bounds {
    [
        [low[0].min(other_low[0]), low[1].min(other_low[1])],
        [high[0].max(other_high[0]), high[1].max(other_high[1])],
    ]
}

/// Returns what two boxes have in common; `None` if that has no area.
pub fn intersection(one: Bounds, other: Bounds) -> Option<Bounds> {
    let low = [0, 1].map(|side| one[0][side].max(other[0][side]));
    let high = [0, 1].map(|side| one[1][side].min(other[1][side]));
    (low[0] < high[0] && low[1] < high[1]).then_some([low, high])
}

// The parts of a box that are outside of another.
pub(crate) fn without(one: Bounds, other: Option<Bounds>) -> impl Iterator<Item = Bounds> {
    let [low, high] = one;
    let shared = other.and_then(|other| intersection(one, other));
    let [near, far] = shared.unwrap_or([[low[0], high[1]], high]);
    let parts = [
        [low, [high[0], near[1]]],
        [[low[0], far[1]], high],
        [[low[0], near[1]], [near[0], far[1]]],
        [[far[0], near[1]], [high[0], far[1]]],
    ];
    let has_area = |[low, high]: &Bounds| low[0] < high[0] && low[1] < high[1];
    parts.into_iter().filter(has_area)
}

pub(crate) fn pixels([low, high]: Bounds) -> f32 {
    (high[0] - low[0]) * (high[1] - low[1])
}

/// Whether a box reaches past another by no more than `slack` on any side.
pub fn contains([low, high]: Bounds, inner: Bounds, slack: f32) -> bool {
    let is_past =
        |side: usize| low[side] > inner[0][side] + slack || high[side] < inner[1][side] - slack;
    !is_past(0) && !is_past(1)
}

pub fn wider([low, high]: Bounds, by: Point) -> Bounds {
    [
        [0, 1].map(|side| low[side] - by[side]),
        [0, 1].map(|side| high[side] + by[side]),
    ]
}

pub(crate) fn whole_pixels([low, high]: Bounds) -> Bounds {
    [low.map(f32::floor), high.map(f32::ceil)]
}

pub(crate) fn pixel_box([low, high]: Bounds) -> (Point, Point) {
    let start = low.map(f32::floor);
    let size = [high[0].ceil() - start[0], high[1].ceil() - start[1]];
    (start, size)
}

//! Rasterizes outlines by adding up the signed area that each edge covers.

mod sums;

use std::mem;

use self::sums::{PIXELS_AT_ONCE, Sums};
use crate::bounds::{Bounds, EVERYWHERE, pixel_box, union};
use crate::path::PathCommand;
use crate::stroke::{Segment, stroke_with};
use crate::{Affine, Point, Stroke};

/// The most a flattened curve deviates from the real one, in pixels.
pub const TOLERANCE: f32 = 0.02;
const TOLERANCE_WITH_AREA_KEPT: f32 = 0.03;
const MAX_SEGMENTS: f32 = 64.0;
const LEAST_COVERED: f32 = 0.5 / 256.0;
const WHOLE: f32 = 1.0 - LEAST_COVERED;

/// The coverage of each pixel in a box, in rows from the top.
#[derive(Debug, PartialEq)]
pub struct Mask<'a> {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub texels: &'a [u8],
}

// Where a curve is at `t`: `start + t * (along + t * (bend + t * turn))`.
struct Curve {
    start: Point,
    along: Point,
    bend: Point,
    turn: Point,
}

#[derive(Clone, Copy, Debug)]
struct OutlineRange {
    end: usize,
    bounds: Bounds,
    even_odd: bool,
    opacity: f32,
}

/// Accumulates outlines in pixel coordinates, reusing its memory.
#[derive(Default)]
pub struct Rasterizer {
    map: Affine,
    area: Option<Bounds>,
    start: Point,
    at: Point,
    edges: Vec<[Point; 2]>,
    whole: Vec<[Point; 2]>,
    segments: Vec<Segment>,
    outlines: Vec<OutlineRange>,
    sums: Sums,
    texels: Vec<u8>,
}

impl Rasterizer {
    /// Starts a new outline; `map` goes from its points to pixels.
    pub fn begin(&mut self, map: Affine) -> &mut Self {
        (self.map, self.area) = (map, None);
        (self.start, self.at) = ([0.0; 2], [0.0; 2]);
        self.edges.clear();
        self.outlines.clear();
        self
    }

    /// Starts a new outline clipped to an area, given by two corners.
    pub fn begin_clipped(&mut self, map: Affine, area: [Point; 2]) -> &mut Self {
        self.begin(map).area = Some(area);
        self
    }

    /// Ends the current outline, so that another can be drawn over it.
    pub fn end(&mut self, even_odd: bool, opacity: f32) {
        self.push(PathCommand::Close);
        let first = self.outlines.last().map_or(0, |outline| outline.end);
        let Some(bounds) = box_of(&self.edges[first..]) else {
            return;
        };
        self.outlines.push(OutlineRange {
            end: self.edges.len(),
            bounds,
            even_odd,
            opacity: opacity.clamp(0.0, 1.0),
        });
    }

    /// Changes the map applied to the next points.
    pub fn set_transform(&mut self, map: Affine) {
        self.map = map;
    }

    pub(crate) fn set_area(&mut self, area: Bounds) {
        self.area = (area != EVERYWHERE).then_some(area);
    }

    pub fn push(&mut self, step: PathCommand) {
        match step {
            PathCommand::Move(to) => {
                self.line(self.start);
                self.start = self.map.apply(to);
                self.at = self.start;
            }
            PathCommand::Line(to) => self.line(self.map.apply(to)),
            PathCommand::Quad(points) => {
                let [control, to] = points.map(|point| self.map.apply(point));
                self.quad(control, to);
            }
            PathCommand::Cubic(points) => {
                let [one, other, to] = points.map(|point| self.map.apply(point));
                self.cubic([one, other], to);
            }
            PathCommand::Close => self.line(self.start),
        }
    }

    // Whether what is between the points shows in the area no more than a line does: there is none of
    // it, or all of it is over or under the area.
    fn is_as_a_line(&self, points: &[Point]) -> bool {
        let Some([low, high]) = self.area else {
            return false;
        };
        let are_past = |side: usize| {
            let is_before = points.iter().all(|point| point[side] <= low[side]);
            is_before || points.iter().all(|point| point[side] >= high[side])
        };
        are_past(0) || are_past(1)
    }

    fn quad(&mut self, control: Point, to: Point) {
        let from = self.at;
        if self.is_as_a_line(&[from, control, to]) {
            return self.line(to);
        }
        let bend = deviation(from, control, to);
        let along = [0, 1].map(|side| 2.0 * (control[side] - from[side]));
        let curve = Curve {
            start: from,
            along,
            bend,
            turn: [0.0; 2],
        };
        self.curve(curve, length(bend) / 4.0, to);
    }

    fn cubic(&mut self, [one, other]: [Point; 2], to: Point) {
        let from = self.at;
        if self.is_as_a_line(&[from, one, other, to]) {
            return self.line(to);
        }
        let bends = [deviation(from, one, other), deviation(one, other, to)];
        let along = [0, 1].map(|side| 3.0 * (one[side] - from[side]));
        let curve = Curve {
            start: from,
            along,
            bend: bends[0].map(|side| 3.0 * side),
            turn: [0, 1].map(|side| bends[1][side] - bends[0][side]),
        };
        let away = length(bends[0]).max(length(bends[1])) * 0.75;
        self.curve(curve, away, to);
    }

    // The points between the lines are a little outside of the curve, so that the lines have its area.
    #[expect(clippy::inline_always, reason = "it runs once per curve")]
    #[inline(always)]
    fn curve(&mut self, curve: Curve, away: f32, to: Point) {
        if away > TOLERANCE {
            let lines = (away / TOLERANCE_WITH_AREA_KEPT).sqrt().ceil();
            let lines = lines.clamp(2.0, MAX_SEGMENTS);
            let out = 1.0 / (6.0 * lines * (lines - 1.0));
            let Curve { bend, turn, .. } = curve;
            let start = [0, 1].map(|side| curve.start[side] - out * bend[side]);
            let along = [0, 1].map(|side| curve.along[side] - 3.0 * out * turn[side]);
            let step = 1.0 / lines;
            self.lines((1..lines as u32).map(|at| {
                let part = at as f32 * step;
                [0, 1].map(|side| {
                    start[side] + part * (along[side] + part * (bend[side] + part * turn[side]))
                })
            }));
        }
        self.line(to);
    }

    pub(crate) fn push_stroke(&mut self, steps: &[PathCommand], stroke: &Stroke, tolerance: f32) {
        let mut memory = mem::take(&mut self.segments);
        stroke_with(&mut memory, steps, stroke, tolerance, &mut |step| {
            self.push(step);
        });
        self.segments = memory;
    }

    /// Returns the bounding box of the outline; `None` when it is empty.
    pub fn bounds(&self) -> Option<[Point; 2]> {
        if self.outlines.is_empty() {
            return box_of(&self.edges);
        }
        let outlines = self.outlines.iter().map(|outline| outline.bounds);
        outlines.reduce(union)
    }

    // Gives the coverage in each of some areas of the outline that has just ended, which is followed
    // once for all of them.
    pub(crate) fn masks_in(&mut self, areas: &[Bounds], mut each: impl FnMut(&Mask)) {
        let Some(mut outline) = self.outlines.pop() else {
            return;
        };
        let whole = mem::replace(&mut self.edges, mem::take(&mut self.whole));
        for area in areas {
            self.edges.clear();
            for [from, to] in &whole {
                if !is_beside(*from, *to, *area) {
                    clip_line(*from, *to, *area, &mut self.edges);
                }
            }
            let Some(bounds) = box_of(&self.edges) else {
                continue;
            };
            (outline.end, outline.bounds) = (self.edges.len(), bounds);
            self.outlines.clear();
            self.outlines.push(outline);
            if let Some(mask) = self.mask(u32::MAX) {
                each(&mask);
            }
        }
        self.whole = whole;
    }

    /// Returns the coverage; `None` when it is empty or a side is longer than `longest`.
    pub fn mask(&mut self, longest: u32) -> Option<Mask<'_>> {
        let ([left, top], [width, height]) = pixel_box(self.bounds()?);
        let sides = 1.0..=longest as f32;
        if !sides.contains(&width) || !sides.contains(&height) {
            return None;
        }
        let (columns, rows) = (width as usize, height as usize);
        self.texels.clear();
        self.texels.resize(columns * rows + PIXELS_AT_ONCE, 0);
        let Self { sums, texels, .. } = self;
        if self.outlines.is_empty() {
            let (corner, size) = ([left, top], [columns, rows]);
            sums.add_edges(&self.edges, corner, size, |row, changes, covered| {
                draw_row(changes, covered, &mut texels[row * columns..]);
            });
        }
        let mut first = 0;
        for outline in &self.outlines {
            let edges = &self.edges[first..outline.end];
            first = outline.end;
            let (corner, size) = pixel_box(outline.bounds);
            let [column, down] = [corner[0] - left, corner[1] - top].map(|side| side as usize);
            let size = size.map(|side| side as usize);
            sums.add_edges(edges, corner, size, |row, changes, covered| {
                let below = &mut texels[(down + row) * columns + column..];
                outline.blend(changes, covered, below);
            });
        }
        self.texels.truncate(columns * rows);
        Some(Mask {
            left: left as i32,
            top: top as i32,
            width: width as u32,
            height: height as u32,
            texels: &self.texels,
        })
    }

    pub(crate) fn hold_mask(
        &mut self,
        corner: [i32; 2],
        width: usize,
        texels: impl Iterator<Item = u8>,
    ) -> Mask<'_> {
        self.texels.clear();
        self.texels.extend(texels);
        self.held(corner, width)
    }

    pub(crate) fn hold_rows<'r>(
        &mut self,
        corner: [i32; 2],
        width: usize,
        rows: impl Iterator<Item = &'r [u8]>,
        opacity: f32,
    ) -> Mask<'_> {
        self.texels.clear();
        rows.for_each(|row| self.texels.extend_from_slice(row));
        if opacity < 1.0 {
            for level in &mut self.texels {
                *level = (f32::from(*level) * opacity + 0.5) as u8;
            }
        }
        self.held(corner, width)
    }

    fn held(&self, [left, top]: [i32; 2], width: usize) -> Mask<'_> {
        Mask {
            left,
            top,
            width: width as u32,
            height: (self.texels.len() / width) as u32,
            texels: &self.texels,
        }
    }

    fn lines(&mut self, points: impl Iterator<Item = Point>) {
        if self.area.is_some() {
            points.for_each(|to| self.line(to));
        } else {
            let at = &mut self.at;
            let edges = points.map(|to| [mem::replace(at, to), to]);
            self.edges.extend(edges);
        }
    }

    #[inline]
    fn line(&mut self, to: Point) {
        let from = mem::replace(&mut self.at, to);
        if from[0] == to[0] {
            return;
        }
        let Some(area) = self.area else {
            return self.edges.push([from, to]);
        };
        if !is_beside(from, to, area) {
            clip_line(from, to, area, &mut self.edges);
        }
    }
}

fn box_of(edges: &[[Point; 2]]) -> Option<Bounds> {
    let mut lowest = *edges.first()?;
    let mut highest = lowest;
    for edge in edges {
        for ((low, high), at) in lowest.iter_mut().zip(&mut highest).zip(edge) {
            *low = [0, 1].map(|side| low[side].min(at[side]));
            *high = [0, 1].map(|side| high[side].max(at[side]));
        }
    }
    let [ends, others] = [0, 1].map(|end| [lowest[end], highest[end]]);
    Some(union(ends, others))
}

// What is over an area covers what is below it, but what is beside it covers nothing there.
fn is_beside([from, _]: Point, [to, _]: Point, [[first, _], [last, _]]: Bounds) -> bool {
    from.max(to) <= first || from.min(to) >= last
}

#[inline(never)]
fn clip_line(from: Point, to: Point, [low, high]: Bounds, edges: &mut Vec<[Point; 2]>) {
    let mut push = |from: Point, to: Point| {
        if from[0] != to[0] {
            edges.push([from, to]);
        }
    };
    let within = |[x, _]: Point| x.clamp(low[0], high[0]);
    let (left, right) = (within(from), within(to));
    if left == right {
        return;
    }
    let slope = (to[1] - from[1]) / (to[0] - from[0]);
    let at = |x: f32| from[1] + (x - from[0]) * slope;
    let ends = [[left, at(left)], [right, at(right)]];
    let mut last = ends[0];
    let mut sides = [low[1], high[1]];
    if ends[0][1] > ends[1][1] {
        sides.reverse();
    }
    let beside = |[x, y]: Point| [x, y.clamp(low[1], high[1])];
    for side in sides {
        if (ends[0][1] < side) != (ends[1][1] < side) {
            let x = (from[0] + (side - from[1]) / slope).clamp(left.min(right), left.max(right));
            push(beside(last), [x, side]);
            last = [x, side];
        }
    }
    push(beside(last), beside(ends[1]));
}

// What goes past the end of the row is in the next one, which is drawn later.
fn draw_row(changes: &[f32], covered: &mut [f32], texels: &mut [u8]) {
    let texels = &mut texels[..changes.len()];
    for ((covered, change), texel) in covered.iter_mut().zip(changes).zip(texels) {
        *covered += change;
        *texel = level(covered.abs().min(1.0) * 255.0);
    }
}

impl OutlineRange {
    fn blend(&self, changes: &[f32], covered: &mut [f32], below: &mut [u8]) {
        let (changes, _) = changes.as_chunks::<PIXELS_AT_ONCE>();
        let (covered, _) = covered.as_chunks_mut::<PIXELS_AT_ONCE>();
        let (below, _) = below.as_chunks_mut::<PIXELS_AT_ONCE>();
        let most_inside = if self.even_odd {
            2.0 - WHOLE
        } else {
            f32::INFINITY
        };
        for ((changes, covered), below) in changes.iter().zip(covered).zip(below) {
            for (covered, change) in covered.iter_mut().zip(changes) {
                *covered += change;
            }
            let sizes = covered.map(|covered| covered.abs().to_bits());
            let most = sizes.iter().copied().fold(0, u32::max);
            if most < LEAST_COVERED.to_bits() {
                continue;
            }
            let least = sizes.iter().copied().fold(u32::MAX, u32::min);
            let is_inside = least > WHOLE.to_bits() && most < most_inside.to_bits();
            if is_inside && self.opacity == 1.0 {
                *below = [u8::MAX; PIXELS_AT_ONCE];
                continue;
            }
            for (covered, below) in covered.iter().zip(below) {
                let inside = if self.even_odd {
                    let loops = covered - 2.0 * (covered * 0.5).floor();
                    1.0 - (loops - 1.0).abs()
                } else {
                    covered.abs().min(1.0)
                };
                let before = f32::from(*below);
                *below = level(before + (255.0 - before) * inside * self.opacity);
            }
        }
    }
}

fn level(of_255: f32) -> u8 {
    (of_255 + 0.5) as u32 as u8
}

fn length([across, down]: Point) -> f32 {
    (across * across + down * down).sqrt()
}

pub(crate) fn flatten_quad(
    from: Point,
    control: Point,
    to: Point,
    tolerance: f32,
    least: f32,
    mut line: impl FnMut(Point, Point),
) {
    let bend = deviation(from, control, to);
    let lines = segment_count(bend[0].hypot(bend[1]) / 4.0, tolerance, least);
    for step in 1..lines as u32 {
        let part = step as f32 / lines;
        let along = [0, 1].map(|side| 2.0 * (control[side] - from[side]));
        line(
            [0, 1].map(|side| from[side] + part * (along[side] + part * bend[side])),
            [0, 1].map(|side| along[side] + 2.0 * part * bend[side]),
        );
    }
    line(to, [0, 1].map(|side| to[side] - control[side]));
}

pub(crate) fn flatten_cubic(
    from: Point,
    controls: [Point; 2],
    to: Point,
    tolerance: f32,
    least: f32,
    mut line: impl FnMut(Point, Point),
) {
    let bends = [
        deviation(from, controls[0], controls[1]),
        deviation(controls[0], controls[1], to),
    ];
    let most = bends.map(|bend| bend[0].hypot(bend[1]));
    let lines = segment_count(most[0].max(most[1]) * 0.75, tolerance, least);
    for step in 1..lines as u32 {
        let part = step as f32 / lines;
        let along = [0, 1].map(|side| 3.0 * (controls[0][side] - from[side]));
        let turn = [0, 1].map(|side| bends[1][side] - bends[0][side]);
        let bend = bends[0].map(|side| 3.0 * side);
        line(
            [0, 1].map(|side| {
                from[side] + part * (along[side] + part * (bend[side] + part * turn[side]))
            }),
            [0, 1].map(|side| along[side] + part * (2.0 * bend[side] + 3.0 * part * turn[side])),
        );
    }
    let before = if controls[1] == to {
        controls[0]
    } else {
        controls[1]
    };
    line(to, [0, 1].map(|side| to[side] - before[side]));
}

fn deviation(from: Point, control: Point, to: Point) -> Point {
    [0, 1].map(|side| from[side] - 2.0 * control[side] + to[side])
}

fn segment_count(away: f32, tolerance: f32, least: f32) -> f32 {
    let enough = (away / tolerance).sqrt().ceil().max(least);
    enough.clamp(1.0, MAX_SEGMENTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONGEST: u32 = 4096;

    fn contour(rasterizer: &mut Rasterizer, points: &[Point]) {
        for (at, point) in points.iter().enumerate() {
            rasterizer.push(match at {
                0 => PathCommand::Move(*point),
                _ => PathCommand::Line(*point),
            });
        }
        rasterizer.push(PathCommand::Close);
    }

    fn square(low: f32, high: f32) -> [Point; 4] {
        [[low, low], [high, low], [high, high], [low, high]]
    }

    fn total(mask: &Mask) -> f32 {
        let texels = mask.texels.iter();
        texels.map(|texel| f32::from(*texel)).sum::<f32>() / 255.0
    }

    #[test]
    fn a_square_covers_the_part_of_each_pixel_that_it_is_in() {
        let mut rasterizer = Rasterizer::default();
        contour(rasterizer.begin(Affine::default()), &square(1.5, 3.25));
        let mask = rasterizer.mask(LONGEST).expect("a square");
        assert_eq!((mask.left, mask.top), (1, 1));
        assert_eq!((mask.width, mask.height), (3, 3));
        assert_eq!(mask.texels, [64, 128, 32, 128, 255, 64, 32, 64, 16]);
    }

    #[test]
    fn a_curve_may_go_straight_down_the_side_of_a_square() {
        let mut rasterizer = Rasterizer::default();
        for has_outlines in [false, true] {
            rasterizer.begin(Affine::default());
            for step in [
                PathCommand::Move([0.0, 0.0]),
                PathCommand::Line([16.0, 0.0]),
                PathCommand::Quad([[16.0, 1.0], [16.0, 16.0]]),
                PathCommand::Line([0.0, 16.0]),
                PathCommand::Close,
            ] {
                rasterizer.push(step);
            }
            if has_outlines {
                rasterizer.end(false, 1.0);
            }
            let mask = rasterizer.mask(LONGEST).expect("a square");
            assert_eq!(mask.texels, [255; 256]);
        }
    }

    #[test]
    fn it_does_not_matter_which_way_an_outline_goes_around() {
        let mut rasterizer = Rasterizer::default();
        let points = [[0.3, 0.2], [9.1, 2.7], [5.5, 11.9], [1.8, 7.7]];
        contour(rasterizer.begin(Affine::default()), &points);
        let around = rasterizer.mask(LONGEST).map(|mask| mask.texels.to_vec());
        let back: Vec<_> = points.into_iter().rev().collect();
        contour(rasterizer.begin(Affine::default()), &back);
        let back = rasterizer.mask(LONGEST).map(|mask| mask.texels.to_vec());
        assert_eq!(around, back);
    }

    #[test]
    fn contours_the_same_way_join_and_the_other_way_cut_a_hole() {
        let mut rasterizer = Rasterizer::default();
        rasterizer.begin(Affine::default());
        contour(&mut rasterizer, &square(0.0, 8.0));
        contour(&mut rasterizer, &square(2.0, 6.0));
        let whole = rasterizer.mask(LONGEST).expect("squares");
        assert_eq!(whole.texels, [255; 64], "one in the other");

        rasterizer.begin(Affine::default());
        contour(&mut rasterizer, &square(0.0, 8.0));
        let mut hole = square(2.0, 6.0);
        hole.reverse();
        contour(&mut rasterizer, &hole);
        let mask = rasterizer.mask(LONGEST).expect("a frame");
        assert_eq!(total(&mask), 48.0);
        assert_eq!((mask.texels[0], mask.texels[3 * 8 + 3]), (255, 0));
    }

    #[test]
    fn slanted_edges_cover_their_area_whatever_they_cross() {
        let mut rasterizer = Rasterizer::default();
        for step in 0..200_u32 {
            let part = step as f32 / 200.0;
            let points = [
                [part, 3.0 * part],
                [40.0 - 7.0 * part, 0.5 + part],
                [17.0 * part, 25.0 + part],
            ];
            contour(rasterizer.begin(Affine::default()), &points);
            let mask = rasterizer.mask(LONGEST).expect("a triangle");
            let [a, b, c] = points;
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            let off = (total(&mask) - area / 2.0).abs();
            assert!(off < 0.3, "step {step}: off by {off} of {area}");
        }
    }

    #[test]
    fn a_circle_of_curves_has_its_area_and_is_even() {
        const BEND: f32 = 0.552_285;
        for radius in [3.0_f32, 11.0, 60.0] {
            let mut rasterizer = Rasterizer::default();
            let middle = radius.ceil();
            rasterizer.begin(Affine([radius, 0.0, 0.0, radius, middle, middle]));
            rasterizer.push(PathCommand::Move([1.0, 0.0]));
            for quarter in [
                [[1.0, BEND], [BEND, 1.0], [0.0, 1.0]],
                [[-BEND, 1.0], [-1.0, BEND], [-1.0, 0.0]],
                [[-1.0, -BEND], [-BEND, -1.0], [0.0, -1.0]],
                [[BEND, -1.0], [1.0, -BEND], [1.0, 0.0]],
            ] {
                rasterizer.push(PathCommand::Cubic(quarter));
            }
            let mask = rasterizer.mask(LONGEST).expect("a circle");
            let area = std::f32::consts::PI * radius * radius;
            assert!((total(&mask) / area - 1.0).abs() < 0.01, "radius {radius}");
            let across = mask.width as usize;
            for row in mask.texels.chunks_exact(across) {
                let mirrored = row.iter().rev();
                let even = row.iter().zip(mirrored).all(|(a, b)| a.abs_diff(*b) <= 1);
                assert!(even, "radius {radius}: {row:?}");
            }
        }
    }

    #[test]
    fn wide_parts_with_no_edge_are_covered_as_their_sides() {
        let mut rasterizer = Rasterizer::default();
        for (outer, inner) in [(90.7, 40.0), (71.0, 23.2), (33.4, 18.6)] {
            let mut draw = |ends: bool| {
                rasterizer.begin(Affine::default());
                contour(&mut rasterizer, &square(0.3, outer));
                let mut hole = square(2.5, inner);
                hole.reverse();
                contour(&mut rasterizer, &hole);
                if ends {
                    rasterizer.end(false, 1.0);
                }
                let mask = rasterizer.mask(LONGEST).expect("a frame");
                mask.texels.to_vec()
            };
            assert_eq!(draw(true), draw(false), "{outer} around {inner}");
        }
    }

    #[test]
    fn what_has_no_area_or_too_long_a_side_has_no_mask() {
        let mut rasterizer = Rasterizer::default();
        assert_eq!(rasterizer.mask(LONGEST), None);
        rasterizer.begin(Affine::default());
        rasterizer.push(PathCommand::Move([3.0, 3.0]));
        rasterizer.push(PathCommand::Close);
        assert_eq!(rasterizer.mask(LONGEST), None, "a point");
        contour(rasterizer.begin(Affine::default()), &square(0.0, 65.0));
        assert_eq!(rasterizer.mask(64), None);
        assert!(rasterizer.mask(65).is_some());
        let far = [[0.0, 0.0], [f32::INFINITY, 1.0], [f32::NAN, 9.0]];
        contour(rasterizer.begin(Affine::default()), &far);
        assert_eq!(rasterizer.mask(LONGEST), None);
    }

    #[test]
    fn an_outline_goes_over_the_ones_before_it() {
        let mut rasterizer = Rasterizer::default();
        rasterizer.begin(Affine::default());
        contour(&mut rasterizer, &square(0.0, 4.0));
        rasterizer.end(false, 1.0);
        let mut back = square(2.0, 6.0);
        back.reverse();
        contour(&mut rasterizer, &back);
        rasterizer.end(false, 1.0);
        let mask = rasterizer.mask(LONGEST).expect("squares");
        assert_eq!(total(&mask), 28.0, "whichever way each goes around");

        rasterizer.begin(Affine::default());
        for _ in 0..2 {
            contour(&mut rasterizer, &square(0.0, 1.0));
            rasterizer.end(false, 0.5);
        }
        let mask = rasterizer.mask(LONGEST).expect("squares");
        assert_eq!(mask.texels, [192], "half, and half of what is left");
    }

    #[test]
    fn what_shows_in_an_area_is_what_would_show_there_without_one() {
        let points = [
            [-9.0, 3.0],
            [14.5, -7.0],
            [31.0, 12.2],
            [6.3, 40.0],
            [2.0, 9.0],
        ];
        let mut rasterizer = Rasterizer::default();
        contour(rasterizer.begin(Affine::default()), &points);
        let whole = rasterizer.mask(LONGEST).expect("a shape");
        let (left, top, width) = (whole.left, whole.top, whole.width as i32);
        let texels = whole.texels.to_vec();
        for [low, high] in [[[2.0, 1.0], [20.0, 25.0]], [[-20.0; 2], [5.0; 2]]] {
            contour(
                rasterizer.begin_clipped(Affine::default(), [low, high]),
                &points,
            );
            let part = rasterizer.mask(LONGEST).expect("some of it");
            assert!(part.left as f32 >= low[0] && part.top as f32 >= low[1]);
            assert!((part.left + part.width as i32) as f32 <= high[0]);
            for (at, texel) in part.texels.iter().enumerate() {
                let (row, column) = (at / part.width as usize, at % part.width as usize);
                let (x, y) = (part.left + column as i32, part.top + row as i32);
                let there = ((y - top) * width + x - left) as usize;
                assert!(texel.abs_diff(texels[there]) <= 1, "at {x}, {y}");
            }
        }
        let away = [[90.0, 90.0], [99.0, 99.0]];
        contour(rasterizer.begin_clipped(Affine::default(), away), &points);
        assert_eq!(rasterizer.mask(LONGEST), None);
    }

    #[test]
    fn what_is_in_two_loops_may_be_outside() {
        let mut rasterizer = Rasterizer::default();
        for (even_odd, inside) in [(false, 64.0), (true, 48.0)] {
            rasterizer.begin(Affine::default());
            contour(&mut rasterizer, &square(0.0, 8.0));
            contour(&mut rasterizer, &square(2.0, 6.0));
            rasterizer.end(even_odd, 1.0);
            let mask = rasterizer.mask(LONGEST).expect("squares");
            assert_eq!(total(&mask), inside);
        }
    }
}

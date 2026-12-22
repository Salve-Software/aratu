//! Draws outlines: how much of each pixel is inside, from what every edge covers to its right.

use crate::path::Step;
use crate::{Affine, Point};

/// How far the lines that stand for a curve may be from it, in pixels.
pub(crate) const TOLERANCE: f32 = 0.02;
/// The most lines a curve is made of.
const MOST_LINES: f32 = 64.0;

/// How much of each pixel of a box an outline covers, row after row down from its corner.
#[derive(Debug, PartialEq)]
pub struct Mask<'a> {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub texels: &'a [u8],
}

/// An outline among others: where its edges end, how its insides are told and how much it shows.
#[derive(Clone, Copy, Debug)]
struct Outline {
    end: usize,
    even_odd: bool,
    opacity: f32,
}

/// Takes outlines a step at a time, in pixels with rows going down, in memory it keeps.
#[derive(Default)]
pub struct Rasterizer {
    map: Affine,
    area: Option<[Point; 2]>,
    start: Point,
    at: Point,
    edges: Vec<[Point; 2]>,
    outlines: Vec<Outline>,
    changes: Vec<f32>,
    texels: Vec<u8>,
}

impl Rasterizer {
    /// Starts over, for an outline whose points `map` takes to pixels.
    pub fn begin(&mut self, map: Affine) -> &mut Self {
        (self.map, self.area) = (map, None);
        self.edges.clear();
        self.outlines.clear();
        self
    }

    /// Starts over for what shows in an area, from its left top corner to its right bottom one.
    pub fn begin_in(&mut self, map: Affine, area: [Point; 2]) -> &mut Self {
        self.begin(map).area = Some(area);
        self
    }

    /// Ends an outline that others go over; `even_odd` has what is in two of its loops be outside.
    pub fn end(&mut self, even_odd: bool, opacity: f32) {
        self.take(Step::Close);
        self.outlines.push(Outline {
            end: self.edges.len(),
            even_odd,
            opacity: opacity.clamp(0.0, 1.0),
        });
    }

    /// Has `map` take the points from now on to pixels.
    pub fn go_by(&mut self, map: Affine) {
        self.map = map;
    }

    /// Goes on with the outline.
    pub fn take(&mut self, step: Step) {
        match step {
            Step::Move(to) => {
                self.line(self.start);
                self.start = self.map.apply(to);
                self.at = self.start;
            }
            Step::Line(to) => self.line(self.map.apply(to)),
            Step::Quad(points) => {
                let (from, [control, to]) = (self.at, points.map(|point| self.map.apply(point)));
                flatten_quad(from, control, to, TOLERANCE, 1.0, |at| self.line(at));
            }
            Step::Cubic(points) => {
                let (from, [one, other, to]) = (self.at, points.map(|at| self.map.apply(at)));
                flatten_cubic(from, [one, other], to, TOLERANCE, 1.0, |at| self.line(at));
            }
            Step::Close => self.line(self.start),
        }
    }

    /// The lowest and the highest ends of the outline; `None` when there is nothing in it.
    pub fn bounds(&self) -> Option<[Point; 2]> {
        let first = self.edges.first()?[0];
        let ends = self.edges.iter().flatten();
        Some(ends.fold([first; 2], |[low, high], [x, y]| {
            [
                [low[0].min(*x), low[1].min(*y)],
                [high[0].max(*x), high[1].max(*y)],
            ]
        }))
    }

    /// What the outline covers; `None` when that is nothing, or a side is longer than `longest`.
    pub fn mask(&mut self, longest: u32) -> Option<Mask<'_>> {
        let [low, high] = self.bounds()?;
        let [left, top] = low.map(f32::floor);
        let (width, height) = (high[0].ceil() - left, high[1].ceil() - top);
        let sides = 1.0..=longest as f32;
        if !sides.contains(&width) || !sides.contains(&height) {
            return None;
        }
        let (columns, rows) = (width as usize, height as usize);
        let changes = &mut self.changes;
        self.texels.clear();
        if self.outlines.is_empty() {
            self.texels.reserve(columns * rows);
            edge_changes(changes, &self.edges, [left, top], columns, rows);
            for row in changes.chunks_exact(columns + 2) {
                let mut covered = 0.0_f32;
                self.texels.extend(row[..columns].iter().map(|change| {
                    covered += change;
                    (covered.abs().min(1.0) * 255.0 + 0.5) as u8
                }));
            }
        } else {
            self.texels.resize(columns * rows, 0);
            let mut first = 0;
            for outline in &self.outlines {
                let edges = &self.edges[first..outline.end];
                edge_changes(changes, edges, [left, top], columns, rows);
                let below = self.texels.chunks_exact_mut(columns);
                for (row, below) in changes.chunks_exact(columns + 2).zip(below) {
                    outline.cover(&row[..columns], below);
                }
                first = outline.end;
            }
        }
        Some(Mask {
            left: left as i32,
            top: top as i32,
            width: width as u32,
            height: height as u32,
            texels: &self.texels,
        })
    }

    fn line(&mut self, to: Point) {
        let from = std::mem::replace(&mut self.at, to);
        let edges = &mut self.edges;
        let mut push = |from: Point, to: Point| {
            if from[1] != to[1] {
                edges.push([from, to]);
            }
        };
        match self.area {
            None => push(from, to),
            Some(area) => cut(from, to, area, push),
        }
    }
}

/// Cuts a line to the rows of an area, and has what is beside the area go along its side instead.
fn cut(from: Point, to: Point, [low, high]: [Point; 2], mut push: impl FnMut(Point, Point)) {
    let within = |[_, y]: Point| y.clamp(low[1], high[1]);
    let (top, bottom) = (within(from), within(to));
    if top == bottom {
        return;
    }
    let slope = (to[0] - from[0]) / (to[1] - from[1]);
    let at = |y: f32| from[0] + (y - from[1]) * slope;
    let ends = [[at(top), top], [at(bottom), bottom]];
    let mut last = ends[0];
    let mut sides = [low[0], high[0]];
    if ends[0][0] > ends[1][0] {
        sides.reverse();
    }
    let beside = |[x, y]: Point| [x.clamp(low[0], high[0]), y];
    for side in sides {
        if (ends[0][0] < side) != (ends[1][0] < side) {
            let y = (from[1] + (side - from[0]) / slope).clamp(top.min(bottom), top.max(bottom));
            push(beside(last), [side, y]);
            last = [side, y];
        }
    }
    push(beside(last), beside(ends[1]));
}

impl Outline {
    /// Goes over a row of what is there with what the outline covers of it.
    fn cover(&self, changes: &[f32], below: &mut [u8]) {
        let mut covered = 0.0_f32;
        for (change, below) in changes.iter().zip(below) {
            covered += change;
            let inside = match self.even_odd {
                true => 1.0 - (covered.rem_euclid(2.0) - 1.0).abs(),
                false => covered.abs().min(1.0),
            };
            let was = f32::from(*below);
            *below = (was + (255.0 - was) * inside * self.opacity + 0.5) as u8;
        }
    }
}

/// Calls `line` with the end of each of the lines that stand for a curve, `least` of them or more.
pub(crate) fn flatten_quad(
    from: Point,
    control: Point,
    to: Point,
    tolerance: f32,
    least: f32,
    mut line: impl FnMut(Point),
) {
    let bend = bend(from, control, to);
    let lines = lines(bend[0].hypot(bend[1]) / 4.0, tolerance, least);
    for step in 1..lines as u32 {
        let part = step as f32 / lines;
        line([0, 1].map(|side| {
            let along = 2.0 * (control[side] - from[side]);
            from[side] + part * (along + part * bend[side])
        }));
    }
    line(to);
}

/// As `flatten_quad`, for a curve with two control points.
pub(crate) fn flatten_cubic(
    from: Point,
    controls: [Point; 2],
    to: Point,
    tolerance: f32,
    least: f32,
    mut line: impl FnMut(Point),
) {
    let bends = [
        bend(from, controls[0], controls[1]),
        bend(controls[0], controls[1], to),
    ];
    let most = bends.map(|bend| bend[0].hypot(bend[1]));
    let lines = lines(most[0].max(most[1]) * 0.75, tolerance, least);
    for step in 1..lines as u32 {
        let part = step as f32 / lines;
        line([0, 1].map(|side| {
            let along = 3.0 * (controls[0][side] - from[side]);
            let turn = bends[1][side] - bends[0][side];
            from[side] + part * (along + part * (3.0 * bends[0][side] + part * turn))
        }));
    }
    line(to);
}

/// How much a point between two others pulls away from the middle of them.
fn bend(from: Point, control: Point, to: Point) -> Point {
    [0, 1].map(|side| from[side] - 2.0 * control[side] + to[side])
}

/// How many lines stand for a curve that one alone would be so far from.
fn lines(away: f32, tolerance: f32, least: f32) -> f32 {
    let enough = (away / tolerance).sqrt().ceil().max(least);
    enough.clamp(1.0, MOST_LINES)
}

/// Works out what some edges change from each pixel of a box to the next, two more in each row.
fn edge_changes(
    changes: &mut Vec<f32>,
    edges: &[[Point; 2]],
    [left, top]: Point,
    columns: usize,
    rows: usize,
) {
    let stride = columns + 2;
    changes.clear();
    changes.resize(stride * rows, 0.0);
    for edge in edges {
        let [from, to] = edge.map(|[x, y]| [x - left, y - top]);
        cover(changes, stride, from, to);
    }
}

/// Adds an edge to every row it goes through; one that goes up takes away what is to its right.
fn cover(changes: &mut [f32], stride: usize, from: Point, to: Point) {
    let (sign, [x, y], end) = match from[1] < to[1] {
        true => (1.0, from, to),
        false => (-1.0, to, from),
    };
    let slope = (end[0] - x) / (end[1] - y);
    let mut at = x;
    for row in y as usize..end[1].ceil() as usize {
        let (top, bottom) = (y.max(row as f32), end[1].min((row + 1) as f32));
        let next = x + (bottom - y) * slope;
        let row = &mut changes[row * stride..][..stride];
        cover_row(row, at, next, sign * (bottom - top));
        at = next;
    }
}

/// Adds a piece of an edge in a row: how much more is covered in each pixel than in the last one.
fn cover_row(row: &mut [f32], from: f32, to: f32, height: f32) {
    let (low, high) = (from.min(to), from.max(to));
    let (first, last) = (low as usize, high as usize);
    if first == last {
        let past = height * ((low + high) * 0.5 - first as f32);
        row[first] += height - past;
        row[first + 1] += past;
        return;
    }
    let slope = height / (high - low);
    let mut at = low;
    for column in first..=last {
        let next = high.min((column + 1) as f32);
        let height = slope * (next - at);
        let past = height * ((at + next) * 0.5 - column as f32);
        row[column] += height - past;
        row[column + 1] += past;
        at = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONGEST: u32 = 4096;

    fn contour(rasterizer: &mut Rasterizer, points: &[Point]) {
        for (at, point) in points.iter().enumerate() {
            rasterizer.take(match at {
                0 => Step::Move(*point),
                _ => Step::Line(*point),
            });
        }
        rasterizer.take(Step::Close);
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
            rasterizer.take(Step::Move([1.0, 0.0]));
            for quarter in [
                [[1.0, BEND], [BEND, 1.0], [0.0, 1.0]],
                [[-BEND, 1.0], [-1.0, BEND], [-1.0, 0.0]],
                [[-1.0, -BEND], [-BEND, -1.0], [0.0, -1.0]],
                [[BEND, -1.0], [1.0, -BEND], [1.0, 0.0]],
            ] {
                rasterizer.take(Step::Cubic(quarter));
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
    fn what_has_no_area_or_too_long_a_side_has_no_mask() {
        let mut rasterizer = Rasterizer::default();
        assert_eq!(rasterizer.mask(LONGEST), None);
        rasterizer.begin(Affine::default());
        rasterizer.take(Step::Move([3.0, 3.0]));
        rasterizer.take(Step::Close);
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
            contour(rasterizer.begin_in(Affine::default(), [low, high]), &points);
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
        contour(rasterizer.begin_in(Affine::default(), away), &points);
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

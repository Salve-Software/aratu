//! Lines and the outlines of shapes.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use aratu_scene::Rect;
use aratu_vector::{PathCommand, parse_path};

type Point = [f32; 2];

const FARTHEST: f32 = 1_000_000.0;
const MAX_TURNS: f32 = 16.0;

/// A line, or the outline of a shape, in points from the top left corner of a canvas. A point that
/// is not a number is left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub(super) steps: Vec<PathCommand>,
}

impl Path {
    pub fn new() -> Self {
        Self::default()
    }

    /// A line through points.
    pub fn line(points: impl IntoIterator<Item = Point>) -> Self {
        let mut path = Self::new();
        for point in points {
            path.line_to(point);
        }
        path
    }

    /// A smooth line through points, which goes no higher and no lower than them on its way. Through
    /// one point it is a dot, if its ends are round.
    pub fn curve(points: impl IntoIterator<Item = Point>) -> Self {
        let mut path = Self::new();
        path.curve_to(points);
        path
    }

    pub fn rect(rect: Rect) -> Self {
        let (right, bottom) = (rect.x + rect.w, rect.y + rect.h);
        let corners = [
            [rect.x, rect.y],
            [right, rect.y],
            [right, bottom],
            [rect.x, bottom],
        ];
        let mut path = Self::line(corners);
        path.close();
        path
    }

    pub fn rounded_rect(rect: Rect, radius: f32) -> Self {
        let radius = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
        if radius == 0.0 {
            return Self::rect(rect);
        }
        let (left, right) = (rect.x + radius, rect.x + rect.w - radius);
        let (top, bottom) = (rect.y + radius, rect.y + rect.h - radius);
        let corners = [[right, top], [right, bottom], [left, bottom], [left, top]];
        let mut path = Self::new();
        for (corner, from) in corners.into_iter().zip([-FRAC_PI_2, 0.0, FRAC_PI_2, PI]) {
            path.arc_to(corner, radius, from, FRAC_PI_2);
        }
        path.close();
        path
    }

    pub fn circle(center: Point, radius: f32) -> Self {
        let mut path = Self::arc(center, radius, 0.0, TAU);
        path.close();
        path
    }

    /// A part of a circle, from an angle and as far as `sweep`. Angles are in radians, clockwise
    /// from the right.
    pub fn arc(center: Point, radius: f32, from: f32, sweep: f32) -> Self {
        let mut path = Self::new();
        path.arc_to(center, radius, from, sweep);
        path
    }

    /// The path of an SVG, as in the `d` of its `path`, up to the first mistake in it.
    pub fn svg(data: &str) -> Self {
        let mut steps = Vec::new();
        parse_path(data, &mut steps);
        let mut path = Self::new();
        for step in steps {
            path.push(step);
        }
        path
    }

    /// Starts another line at a point.
    pub fn move_to(&mut self, to: Point) -> &mut Self {
        self.push(PathCommand::Move(to))
    }

    /// Draws a line to a point. The first one of a path only starts it.
    pub fn line_to(&mut self, to: Point) -> &mut Self {
        self.push(PathCommand::Line(to))
    }

    pub fn quad_to(&mut self, control: Point, to: Point) -> &mut Self {
        self.push(PathCommand::Quad([control, to]))
    }

    pub fn cubic_to(&mut self, first: Point, second: Point, to: Point) -> &mut Self {
        self.push(PathCommand::Cubic([first, second, to]))
    }

    /// Draws a line to the first of these points, and goes on through the others as `Path::curve` does.
    pub fn curve_to(&mut self, points: impl IntoIterator<Item = Point>) -> &mut Self {
        let mut points: Vec<Point> = points
            .into_iter()
            .filter(|point| is_finite(*point))
            .collect();
        points.dedup();
        if let Some(first) = points.first() {
            self.line_to(*first);
        }
        if let [only] = points[..] {
            self.line_to(only);
        }
        let slopes = slopes_through(&points);
        for (ends, slopes) in points.windows(2).zip(slopes.windows(2)) {
            let third = distance(ends[0], ends[1]) / 3.0;
            let first = [0, 1].map(|side| ends[0][side] + slopes[0][side] * third);
            let second = [0, 1].map(|side| ends[1][side] - slopes[1][side] * third);
            self.cubic_to(first, second, ends[1]);
        }
        self
    }

    /// Draws a line to the start of an arc, and then the arc, with the angles of `Path::arc`.
    pub fn arc_to(&mut self, center: Point, radius: f32, from: f32, sweep: f32) -> &mut Self {
        let sweep = sweep.clamp(-MAX_TURNS * TAU, MAX_TURNS * TAU);
        let parts = (sweep.abs() / FRAC_PI_2 - 1e-3).ceil().max(1.0);
        let turn = sweep / parts;
        let reach = radius * 4.0 / 3.0 * (turn / 4.0).tan();
        let at = |angle: f32, along: f32| {
            let (up, across) = angle.sin_cos();
            [
                center[0] + radius * across - along * up,
                center[1] + radius * up + along * across,
            ]
        };
        self.line_to(at(from, 0.0));
        for part in 0..parts as u32 {
            let start = from + turn * part as f32;
            let end = start + turn;
            self.cubic_to(at(start, reach), at(end, -reach), at(end, 0.0));
        }
        self
    }

    /// Goes back to where the line started.
    pub fn close(&mut self) -> &mut Self {
        self.push(PathCommand::Close)
    }

    /// The box around the path, without the width of a stroke.
    pub fn bounds(&self) -> Rect {
        let (mut at, mut start) = ([0.0; 2], [0.0; 2]);
        let mut bounds: Option<[Point; 2]> = None;
        let mut include = |point: Point| {
            let [low, high] = bounds.unwrap_or([point; 2]);
            bounds = Some([
                [low[0].min(point[0]), low[1].min(point[1])],
                [high[0].max(point[0]), high[1].max(point[1])],
            ]);
        };
        for step in &self.steps {
            let curve = match *step {
                PathCommand::Move(to) => {
                    start = to;
                    [to; 4]
                }
                PathCommand::Line(to) => [at, at, to, to],
                PathCommand::Quad([control, to]) => {
                    let toward = |end: Point| {
                        [0, 1].map(|side| end[side] + (control[side] - end[side]) * 2.0 / 3.0)
                    };
                    [at, toward(at), toward(to), to]
                }
                PathCommand::Cubic([first, second, to]) => [at, first, second, to],
                PathCommand::Close => [start; 4],
            };
            at = curve[3];
            include(at);
            for part in turning_parts(curve) {
                include(point_at(curve, part));
            }
        }
        bounds.map_or(Rect::default(), |[low, high]| {
            Rect::new(low[0], low[1], high[0] - low[0], high[1] - low[1])
        })
    }

    fn push(&mut self, step: PathCommand) -> &mut Self {
        let near = |point: Point| point.map(|side| side.clamp(-FARTHEST, FARTHEST));
        let are_finite = |points: &[Point]| points.iter().all(|point| is_finite(*point));
        let step = match step {
            PathCommand::Move(to) if are_finite(&[to]) => PathCommand::Move(near(to)),
            PathCommand::Line(to) if are_finite(&[to]) && self.steps.is_empty() => {
                PathCommand::Move(near(to))
            }
            PathCommand::Line(to) if are_finite(&[to]) => PathCommand::Line(near(to)),
            PathCommand::Quad(to) if are_finite(&to) => PathCommand::Quad(to.map(near)),
            PathCommand::Cubic(to) if are_finite(&to) => PathCommand::Cubic(to.map(near)),
            PathCommand::Close if !self.steps.is_empty() => PathCommand::Close,
            _ => return self,
        };
        self.steps.push(step);
        self
    }
}

fn point_at(curve: [Point; 4], part: f32) -> Point {
    let left = 1.0 - part;
    let shares = [
        left * left * left,
        3.0 * left * left * part,
        3.0 * left * part * part,
        part * part * part,
    ];
    [0, 1].map(|side| {
        let sides = curve.iter().map(|point| point[side]);
        sides.zip(shares).map(|(side, share)| side * share).sum()
    })
}

// Where a cubic curve turns back along one of the axes.
fn turning_parts([from, first, second, to]: [Point; 4]) -> impl Iterator<Item = f32> {
    let roots = [0, 1].map(|side| {
        let [from, first, second, to] = [from, first, second, to].map(|point| point[side]);
        let a = to - from + 3.0 * (first - second);
        let b = 2.0 * (from - 2.0 * first + second);
        let c = first - from;
        let root = (b * b - 4.0 * a * c).max(0.0).sqrt();
        let q = -0.5 * (b + root.copysign(b));
        [q / a, c / q]
    });
    let inside = |part: &f32| *part > 0.0 && *part < 1.0;
    roots.into_iter().flatten().filter(inside)
}

fn is_finite(point: Point) -> bool {
    point.iter().all(|side| side.is_finite())
}

fn distance(from: Point, to: Point) -> f32 {
    (to[0] - from[0]).hypot(to[1] - from[1])
}

// Steffen's slopes, for each axis along the length of the line: none is steeper than what the
// neighbors allow, and at a peak it is flat.
fn slopes_through(points: &[Point]) -> Vec<Point> {
    let lengths: Vec<f32> = (points.windows(2))
        .map(|ends| distance(ends[0], ends[1]))
        .collect();
    let secant = |at: usize, side: usize| (points[at + 1][side] - points[at][side]) / lengths[at];
    let slope = |at: usize, side: usize| {
        let last = lengths.len();
        if at == 0 || at == last {
            return secant(at.min(last - 1), side);
        }
        let (before, after) = (secant(at - 1, side), secant(at, side));
        let (first, second) = (lengths[at - 1], lengths[at]);
        let mean = (before * second + after * first) / (first + second);
        let least = before.abs().min(after.abs()).min(mean.abs() / 2.0);
        (before.signum() + after.signum()) * least
    };
    if lengths.is_empty() {
        return vec![[0.0; 2]; points.len()];
    }
    let slopes = (0..points.len()).map(|at| [0, 1].map(|side| slope(at, side)));
    slopes.collect()
}

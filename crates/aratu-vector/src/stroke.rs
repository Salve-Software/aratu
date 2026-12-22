//! Lines as shapes: a piece for each part of a path, its corners and its ends, all the same way
//! around, so that they join where one is over another.

use crate::Point;
use crate::path::Step;
use crate::raster::{flatten_cubic, flatten_quad};

/// How a line ends where the path does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cap {
    #[default]
    Butt,
    Round,
    Square,
}

/// How a line goes around a corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Join {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// A line along a path. A corner sharper than `miter` allows, as SVG counts it, is cut off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub cap: Cap,
    pub join: Join,
    pub miter: f32,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            width: 1.0,
            cap: Cap::Butt,
            join: Join::Miter,
            miter: 4.0,
        }
    }
}

/// A point the line goes through, and whether it may turn there at once.
#[derive(Clone, Copy)]
struct Through {
    at: Point,
    corner: bool,
}

struct Stroker<'a, F> {
    stroke: Stroke,
    half: f32,
    turn: f32,
    points: Vec<Through>,
    draws: bool,
    out: &'a mut F,
}

/// Gives `out` the outline of the line along a path, no farther than `tolerance` from the true one.
pub fn stroke(steps: &[Step], stroke: Stroke, tolerance: f32, out: &mut impl FnMut(Step)) {
    let half = stroke.width / 2.0;
    if half.is_nan() || half <= 0.0 {
        return;
    }
    let mut stroker = Stroker {
        stroke,
        half,
        turn: 2.0 * (1.0 - (tolerance / half).min(0.5)).acos(),
        points: Vec::new(),
        draws: false,
        out,
    };
    let mut start = [0.0; 2];
    for step in steps {
        let from = stroker.points.last().map_or(start, |last| last.at);
        match *step {
            Step::Move(to) => {
                stroker.finish(false);
                start = to;
                stroker.go(to, true);
            }
            Step::Line(to) => {
                stroker.draws = true;
                stroker.go(to, true);
            }
            Step::Quad([control, to]) => {
                let turned = angle(from, control, control, to);
                let least = (turned / stroker.turn).ceil();
                flatten_quad(from, control, to, tolerance, least, |at| {
                    stroker.go(at, false)
                });
                stroker.end_curve();
            }
            Step::Cubic([one, other, to]) => {
                let turned = angle(from, one, one, other) + angle(one, other, other, to);
                let least = (turned / stroker.turn).ceil();
                let controls = [one, other];
                flatten_cubic(from, controls, to, tolerance, least, |at| {
                    stroker.go(at, false)
                });
                stroker.end_curve();
            }
            Step::Close => {
                stroker.draws = true;
                stroker.finish(true);
                stroker.go(start, true);
            }
        }
    }
    stroker.finish(false);
}

/// How far a line turns from the way between two points to that between two others.
fn angle(a: Point, b: Point, c: Point, d: Point) -> f32 {
    match (way(a, b), way(c, d)) {
        (Some(one), Some(other)) => cross(one, other).atan2(dot(one, other)).abs(),
        _ => 0.0,
    }
}

fn way([ax, ay]: Point, [bx, by]: Point) -> Option<Point> {
    let (x, y) = (bx - ax, by - ay);
    let length = x.hypot(y);
    (length > 0.0 && length.is_finite()).then(|| [x / length, y / length])
}

fn cross([ax, ay]: Point, [bx, by]: Point) -> f32 {
    ax * by - ay * bx
}

fn dot([ax, ay]: Point, [bx, by]: Point) -> f32 {
    ax * bx + ay * by
}

/// The point so far from another along a way and to the left of it.
fn beside([x, y]: Point, [across, down]: Point, along: f32, left: f32) -> Point {
    [
        x + across * along - down * left,
        y + down * along + across * left,
    ]
}

impl<F: FnMut(Step)> Stroker<'_, F> {
    fn go(&mut self, at: Point, corner: bool) {
        match self.points.last_mut() {
            Some(last) if last.at == at => last.corner |= corner,
            _ => self.points.push(Through { at, corner }),
        }
    }

    fn end_curve(&mut self) {
        self.draws = true;
        if let Some(last) = self.points.last_mut() {
            last.corner = true;
        }
    }

    fn shape(&mut self, points: impl IntoIterator<Item = Point>) {
        for (at, point) in points.into_iter().enumerate() {
            (self.out)(if at == 0 {
                Step::Move(point)
            } else {
                Step::Line(point)
            });
        }
        (self.out)(Step::Close);
    }

    /// Draws the line through the points so far, and starts over.
    fn finish(&mut self, closed: bool) {
        let mut points = std::mem::take(&mut self.points);
        let draws = std::mem::take(&mut self.draws);
        if closed && points.len() > 1 && points[0].at == points[points.len() - 1].at {
            points.pop();
        }
        if let [Through { at, .. }] = points[..] {
            if draws {
                self.dot(at);
            }
            return;
        }
        let count = points.len();
        let parts = if closed {
            count
        } else {
            count.saturating_sub(1)
        };
        let mut ways = Vec::with_capacity(parts);
        for part in 0..parts {
            let (from, to) = (points[part].at, points[(part + 1) % count].at);
            let Some(way) = way(from, to) else { return };
            self.part(from, to, way);
            ways.push(way);
        }
        let first = usize::from(!closed);
        for (at, through) in points.iter().enumerate().skip(first) {
            if let Some(after) = ways.get(at) {
                let before = ways[(at + parts - 1) % parts];
                self.corner(*through, before, *after);
            }
        }
        if let (false, [first, .., last]) = (closed, &points[..]) {
            let (out, back) = (ways[parts - 1], ways[0].map(|side| -side));
            self.end(last.at, out);
            self.end(first.at, back);
        }
        points.clear();
        self.points = points;
    }

    fn part(&mut self, from: Point, to: Point, way: Point) {
        let half = self.half;
        self.shape([
            beside(from, way, 0.0, half),
            beside(to, way, 0.0, half),
            beside(to, way, 0.0, -half),
            beside(from, way, 0.0, -half),
        ]);
    }

    /// Fills what two parts leave open on the outer side of a corner.
    fn corner(&mut self, Through { at, corner }: Through, before: Point, after: Point) {
        let turned = cross(before, after);
        let along = dot(before, after);
        if turned == 0.0 && along > 0.0 {
            return;
        }
        let left = if turned > 0.0 { -self.half } else { self.half };
        let (one, other) = (beside(at, before, 0.0, left), beside(at, after, 0.0, left));
        let (one, other) = if turned > 0.0 {
            (other, one)
        } else {
            (one, other)
        };
        match self.stroke.join {
            Join::Round if corner => self.fan(at, one, other),
            Join::Bevel if corner => self.shape([at, one, other]),
            _ => {
                let reach = ((1.0 + along) / 2.0).max(0.0);
                if reach * self.stroke.miter * self.stroke.miter < 1.0 {
                    return self.shape([at, one, other]);
                }
                let tip = [0, 1].map(|side| {
                    at[side] + (one[side] + other[side] - 2.0 * at[side]) / (2.0 * reach)
                });
                self.shape([at, one, tip, other]);
            }
        }
    }

    /// A slice of the circle around a point, from one place on it to another, less than all around.
    fn fan(&mut self, at: Point, from: Point, to: Point) {
        let [x, y] = [from[0] - at[0], from[1] - at[1]];
        let to_way = [to[0] - at[0], to[1] - at[1]];
        let mut turned = cross([x, y], to_way).atan2(dot([x, y], to_way));
        if turned > 0.0 {
            turned -= std::f32::consts::TAU;
        }
        let parts = (turned.abs() / self.turn).ceil().max(1.0);
        let around = (1..parts as u32).map(|part| {
            let (sin, cos) = (turned * part as f32 / parts).sin_cos();
            [at[0] + x * cos - y * sin, at[1] + x * sin + y * cos]
        });
        self.shape([at, from].into_iter().chain(around).chain([to]));
    }

    /// The end of a line that goes a way.
    fn end(&mut self, at: Point, way: Point) {
        let half = self.half;
        let (left, right) = (beside(at, way, 0.0, half), beside(at, way, 0.0, -half));
        match self.stroke.cap {
            Cap::Butt => {}
            Cap::Round => self.fan(at, left, right),
            Cap::Square => {
                let far = [beside(at, way, half, half), beside(at, way, half, -half)];
                self.shape([left, far[0], far[1], right]);
            }
        }
    }

    /// A line that goes nowhere: only its two ends.
    fn dot(&mut self, at: Point) {
        self.end(at, [1.0, 0.0]);
        self.end(at, [-1.0, 0.0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Affine, Rasterizer, read_path};

    const SCALE: f32 = 8.0;

    /// How much a line along a path covers, in its own units, and the box it is in.
    fn covered(data: &str, stroke: Stroke) -> (f32, [Point; 2]) {
        let mut steps = Vec::new();
        read_path(data, &mut steps);
        let mut rasterizer = Rasterizer::default();
        rasterizer.begin(Affine::scale(SCALE));
        super::stroke(&steps, stroke, 0.01, &mut |step| rasterizer.take(step));
        let bounds = rasterizer.bounds().unwrap_or_default();
        let texels = rasterizer.mask(4096).map(|mask| mask.texels.to_vec());
        let covered = texels.iter().flatten().map(|texel| f32::from(*texel));
        let area = covered.sum::<f32>() / 255.0 / (SCALE * SCALE);
        (area, bounds.map(|end| end.map(|side| side / SCALE)))
    }

    fn near(value: f32, expected: f32) -> bool {
        (value - expected).abs() <= 0.02 * expected.max(1.0)
    }

    fn line(width: f32, cap: Cap, join: Join) -> Stroke {
        Stroke {
            width,
            cap,
            join,
            ..Stroke::default()
        }
    }

    #[test]
    fn a_line_is_as_wide_as_told_and_ends_as_told() {
        let around = std::f32::consts::PI;
        for (cap, area, from) in [
            (Cap::Butt, 40.0, 10.0),
            (Cap::Round, 40.0 + 4.0 * around, 8.0),
            (Cap::Square, 56.0, 8.0),
        ] {
            let (covered, [low, high]) = covered("M10 10h10", line(4.0, cap, Join::Miter));
            assert!(near(covered, area), "{cap:?}: {covered} and not {area}");
            assert!((low[0] - from).abs() < 0.02 && (low[1] - 8.0).abs() < 0.02);
            assert!((high[1] - 12.0).abs() < 0.02);
        }
    }

    #[test]
    fn a_corner_is_filled_as_told_whichever_way_it_turns() {
        let round = std::f32::consts::PI;
        for corner in [
            "M10 10h10v10",
            "M10 10h10v-10",
            "M20 20v-10h-10",
            "M20 0v10h-10",
        ] {
            for (join, more) in [(Join::Miter, 4.0), (Join::Round, round), (Join::Bevel, 2.0)] {
                let (covered, _) = covered(corner, line(4.0, Cap::Butt, join));
                let area = 80.0 - 4.0 + more;
                assert!(
                    near(covered, area),
                    "{corner} {join:?}: {covered}, not {area}"
                );
            }
        }
    }

    #[test]
    fn a_corner_too_sharp_is_cut_off() {
        let sharp = "M0 10L20 11L0 12";
        let (_, [_, high]) = covered(sharp, line(2.0, Cap::Butt, Join::Miter));
        assert!(high[0] < 21.0, "{high:?}");
        let longer = Stroke {
            miter: 100.0,
            ..line(2.0, Cap::Butt, Join::Miter)
        };
        let (_, [_, high]) = covered(sharp, longer);
        assert!(high[0] > 38.0, "{high:?}");
    }

    #[test]
    fn a_closed_line_has_corners_and_no_ends() {
        for cap in [Cap::Butt, Cap::Round, Cap::Square] {
            let (area, [low, high]) = covered("M10 10h10v10h-10z", line(2.0, cap, Join::Miter));
            assert!(near(area, 80.0), "{cap:?}: {area}");
            assert!((low[0] - 9.0).abs() < 0.02 && (high[1] - 21.0).abs() < 0.02);
        }
        let ends = covered("M10 10h10v10h-10v-10", line(2.0, Cap::Butt, Join::Miter));
        assert!(
            near(ends.0, 79.0),
            "the corner it began in is open: {}",
            ends.0
        );
    }

    #[test]
    fn a_circle_is_a_ring_smooth_on_both_sides() {
        for (radius, width) in [(10.0_f32, 2.0_f32), (3.0, 5.0), (1.0, 1.9)] {
            let ring = format!(
                "M{0} 20A{1} {1} 0 0 1 {2} 20A{1} {1} 0 0 1 {0} 20Z",
                20.0 - radius,
                radius,
                20.0 + radius
            );
            let (area, _) = covered(&ring, line(width, Cap::Butt, Join::Miter));
            let expected = std::f32::consts::TAU * radius * width;
            assert!(
                near(area, expected),
                "{radius} and {width}: {area}, not {expected}"
            );
        }
    }

    #[test]
    fn a_line_that_goes_nowhere_is_a_dot_if_it_has_ends() {
        let dot = |cap| covered("M10 10h0", line(4.0, cap, Join::Miter)).0;
        assert_eq!(dot(Cap::Butt), 0.0);
        assert!(near(dot(Cap::Round), 4.0 * std::f32::consts::PI));
        assert!(near(dot(Cap::Square), 16.0));
        assert_eq!(covered("M10 10", line(4.0, Cap::Round, Join::Miter)).0, 0.0);
        assert_eq!(covered("M1 1h9", line(0.0, Cap::Round, Join::Round)).0, 0.0);
    }

    #[test]
    fn parts_over_each_other_count_once() {
        let cross = covered("M0 10h20M10 0v20", line(4.0, Cap::Butt, Join::Miter));
        assert!(near(cross.0, 160.0 - 16.0), "{}", cross.0);
        let back = covered("M0 10h20h-20", line(4.0, Cap::Butt, Join::Miter));
        assert!(near(back.0, 80.0), "{}", back.0);
    }
}

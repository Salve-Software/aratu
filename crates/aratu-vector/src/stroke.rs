//! Turns strokes into outlines: segments, joins and caps, all with the same winding.

mod dashes;

use std::f32::consts::TAU;
use std::mem;

use crate::Point;
use crate::path::PathCommand;
use crate::raster::{flatten_cubic, flatten_quad};

const MAX_PARTS_OF_A_TURN: f32 = 1024.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cap {
    #[default]
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Join {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// The style of a stroke. Joins sharper than `miter` are beveled.
/// `dashes` has lengths drawn and skipped in turns; none for a solid line.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub cap: Cap,
    pub join: Join,
    pub miter: f32,
    pub dashes: Vec<f32>,
    pub dash_offset: f32,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            width: 1.0,
            cap: Cap::Butt,
            join: Join::Miter,
            miter: 4.0,
            dashes: Vec::new(),
            dash_offset: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct Vertex {
    at: Point,
    corner: bool,
}

struct Stroker<'a, F> {
    stroke: &'a Stroke,
    is_dashed: bool,
    half: f32,
    turn: f32,
    points: Vec<Vertex>,
    ways: Vec<Point>,
    draws: bool,
    out: &'a mut F,
}

/// Emits the outline of a stroked path, accurate to `tolerance`.
pub fn stroke_path(
    steps: &[PathCommand],
    stroke: &Stroke,
    tolerance: f32,
    out: &mut impl FnMut(PathCommand),
) {
    let half = stroke.width / 2.0;
    if half.is_nan() || half <= 0.0 {
        return;
    }
    let turn = 2.0 * (1.0 - (tolerance / half).min(0.5)).acos();
    let mut stroker = Stroker {
        stroke,
        is_dashed: stroke.dash_count(steps) > 0,
        half,
        turn: turn.max(TAU / MAX_PARTS_OF_A_TURN),
        points: Vec::new(),
        ways: Vec::new(),
        draws: false,
        out,
    };
    let mut start = [0.0; 2];
    for step in steps {
        let from = stroker.points.last().map_or(start, |last| last.at);
        match *step {
            PathCommand::Move(to) => {
                stroker.finish_subpath(false);
                start = to;
                stroker.line_to(to, true);
            }
            PathCommand::Line(to) => {
                stroker.draws = true;
                stroker.line_to(to, true);
            }
            PathCommand::Quad([control, to]) => {
                let turned = turn_angle(from, control, control, to);
                let least = (turned / stroker.turn).ceil();
                flatten_quad(from, control, to, tolerance, least, |at| {
                    stroker.line_to(at, false);
                });
                stroker.end_curve();
            }
            PathCommand::Cubic([one, other, to]) => {
                let turned = turn_angle(from, one, one, other) + turn_angle(one, other, other, to);
                let least = (turned / stroker.turn).ceil();
                let controls = [one, other];
                flatten_cubic(from, controls, to, tolerance, least, |at| {
                    stroker.line_to(at, false);
                });
                stroker.end_curve();
            }
            PathCommand::Close => {
                stroker.draws = true;
                stroker.finish_subpath(true);
                stroker.line_to(start, true);
            }
        }
    }
    stroker.finish_subpath(false);
}

fn turn_angle(a: Point, b: Point, c: Point, d: Point) -> f32 {
    match (direction(a, b), direction(c, d)) {
        (Some(one), Some(other)) => cross(one, other).atan2(dot(one, other)).abs(),
        _ => 0.0,
    }
}

fn direction([ax, ay]: Point, [bx, by]: Point) -> Option<Point> {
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

fn offset_point([x, y]: Point, [across, down]: Point, along: f32, left: f32) -> Point {
    [
        x + across * along - down * left,
        y + down * along + across * left,
    ]
}

impl<F: FnMut(PathCommand)> Stroker<'_, F> {
    fn line_to(&mut self, at: Point, corner: bool) {
        match self.points.last_mut() {
            Some(last) if last.at == at => last.corner |= corner,
            _ => self.points.push(Vertex { at, corner }),
        }
    }

    fn end_curve(&mut self) {
        self.draws = true;
        if let Some(last) = self.points.last_mut() {
            last.corner = true;
        }
    }

    fn emit_polygon(&mut self, points: impl IntoIterator<Item = Point>) {
        for (at, point) in points.into_iter().enumerate() {
            (self.out)(if at == 0 {
                PathCommand::Move(point)
            } else {
                PathCommand::Line(point)
            });
        }
        (self.out)(PathCommand::Close);
    }

    fn finish_subpath(&mut self, closed: bool) {
        let mut points = mem::take(&mut self.points);
        let draws = mem::take(&mut self.draws);
        if closed && points.len() > 1 && points[0].at == points[points.len() - 1].at {
            points.pop();
        }
        match points[..] {
            [] => {}
            [Vertex { at, .. }] if draws => self.caps(at, [1.0, 0.0]),
            [_] => {}
            _ if self.is_dashed => self.dashed_line(&points, closed),
            _ => self.line(&points, closed),
        }
        points.clear();
        self.points = points;
    }

    fn line(&mut self, points: &[Vertex], closed: bool) {
        let count = points.len();
        let parts = if closed {
            count
        } else {
            count.saturating_sub(1)
        };
        let mut ways = mem::take(&mut self.ways);
        ways.clear();
        for part in 0..parts {
            let (from, to) = (points[part].at, points[(part + 1) % count].at);
            let Some(way) = direction(from, to) else {
                return;
            };
            self.segment(from, to, way);
            ways.push(way);
        }
        let first = usize::from(!closed);
        for (at, through) in points.iter().enumerate().skip(first) {
            if let Some(after) = ways.get(at) {
                let before = ways[(at + parts - 1) % parts];
                self.join(*through, before, *after);
            }
        }
        if let (false, [first, .., last]) = (closed, points) {
            let (out, back) = (ways[parts - 1], ways[0].map(|side| -side));
            self.cap(last.at, out);
            self.cap(first.at, back);
        }
        self.ways = ways;
    }

    fn segment(&mut self, from: Point, to: Point, way: Point) {
        let half = self.half;
        self.emit_polygon([
            offset_point(from, way, 0.0, half),
            offset_point(to, way, 0.0, half),
            offset_point(to, way, 0.0, -half),
            offset_point(from, way, 0.0, -half),
        ]);
    }

    fn join(&mut self, Vertex { at, corner }: Vertex, before: Point, after: Point) {
        let turned = cross(before, after);
        let along = dot(before, after);
        if turned == 0.0 && along > 0.0 {
            return;
        }
        let left = if turned > 0.0 { -self.half } else { self.half };
        let (one, other) = (
            offset_point(at, before, 0.0, left),
            offset_point(at, after, 0.0, left),
        );
        let (one, other) = if turned > 0.0 {
            (other, one)
        } else {
            (one, other)
        };
        match self.stroke.join {
            Join::Round if corner => self.pie_slice(at, one, other),
            Join::Bevel if corner => self.emit_polygon([at, one, other]),
            _ => {
                let reach = f32::midpoint(1.0, along).max(0.0);
                if reach * self.stroke.miter * self.stroke.miter < 1.0 {
                    return self.emit_polygon([at, one, other]);
                }
                let tip = [0, 1].map(|side| {
                    at[side] + (one[side] + other[side] - 2.0 * at[side]) / (2.0 * reach)
                });
                self.emit_polygon([at, one, tip, other]);
            }
        }
    }

    fn pie_slice(&mut self, at: Point, from: Point, to: Point) {
        let [x, y] = [from[0] - at[0], from[1] - at[1]];
        let to_way = [to[0] - at[0], to[1] - at[1]];
        let mut turned = cross([x, y], to_way).atan2(dot([x, y], to_way));
        if turned > 0.0 {
            turned -= TAU;
        }
        let parts = (turned.abs() / self.turn).ceil().max(1.0);
        let around = (1..parts as u32).map(|part| {
            let (sin, cos) = (turned * part as f32 / parts).sin_cos();
            [at[0] + x * cos - y * sin, at[1] + x * sin + y * cos]
        });
        self.emit_polygon([at, from].into_iter().chain(around).chain([to]));
    }

    fn cap(&mut self, at: Point, way: Point) {
        let half = self.half;
        let (left, right) = (
            offset_point(at, way, 0.0, half),
            offset_point(at, way, 0.0, -half),
        );
        match self.stroke.cap {
            Cap::Butt => {}
            Cap::Round => self.pie_slice(at, left, right),
            Cap::Square => {
                let far = [
                    offset_point(at, way, half, half),
                    offset_point(at, way, half, -half),
                ];
                self.emit_polygon([left, far[0], far[1], right]);
            }
        }
    }

    fn caps(&mut self, at: Point, way: Point) {
        self.cap(at, way);
        self.cap(at, way.map(|side| -side));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Affine, Rasterizer, parse_path};

    const SCALE: f32 = 8.0;

    fn covered(data: &str, stroke: Stroke) -> (f32, [Point; 2]) {
        let mut steps = Vec::new();
        parse_path(data, &mut steps);
        let mut rasterizer = Rasterizer::default();
        rasterizer.begin(Affine::scale(SCALE));
        super::stroke_path(&steps, &stroke, 0.01, &mut |step| rasterizer.push(step));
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
    fn a_round_stroke_of_any_width_has_few_parts() {
        let round = line(1e38, Cap::Round, Join::Round);
        let mut commands = 0;
        let steps = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]].map(PathCommand::Line);
        super::stroke_path(&steps, &round, 0.01, &mut |_| commands += 1);
        assert!((500..5_000).contains(&commands), "{commands} commands");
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

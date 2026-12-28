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

impl Stroke {
    pub fn new(width: f32) -> Self {
        Self {
            width,
            ..Self::default()
        }
    }

    /// Rounds the ends and the corners.
    pub fn rounded(self) -> Self {
        Self {
            cap: Cap::Round,
            join: Join::Round,
            ..self
        }
    }

    /// Draws and skips these lengths in turns.
    pub fn dashed(self, lengths: impl Into<Vec<f32>>) -> Self {
        Self {
            dashes: lengths.into(),
            ..self
        }
    }

    /// Returns how far from its line it may be drawn, with its corners and its ends.
    pub fn reach(&self) -> f32 {
        let corner = match self.join {
            Join::Miter => self.miter.max(1.0),
            Join::Round | Join::Bevel => 1.0,
        };
        self.width / 2.0 * corner.max(std::f32::consts::SQRT_2)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Segment {
    from: Point,
    to: Point,
    ways: [Point; 2],
    ends_at_corner: bool,
}

struct Stroker<'a, F> {
    stroke: &'a Stroke,
    is_dashed: bool,
    half: f32,
    turn: f32,
    tolerance: f32,
    at: Point,
    way: Option<Point>,
    segments: Vec<Segment>,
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
    stroke_with(&mut Vec::new(), steps, stroke, tolerance, out);
}

pub(crate) fn stroke_with(
    memory: &mut Vec<Segment>,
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
        tolerance,
        at: [0.0; 2],
        way: None,
        segments: mem::take(memory),
        draws: false,
        out,
    };
    let mut start = [0.0; 2];
    for step in steps {
        match *step {
            PathCommand::Move(to) => {
                stroker.finish_subpath(false);
                start = to;
                stroker.at = to;
            }
            PathCommand::Line(to) => stroker.line_to(to),
            PathCommand::Quad([control, to]) => stroker.quad_to(control, to),
            PathCommand::Cubic([one, other, to]) => stroker.cubic_to([one, other], to),
            PathCommand::Close => {
                stroker.line_to(start);
                stroker.finish_subpath(true);
                stroker.at = start;
            }
        }
    }
    stroker.finish_subpath(false);
    *memory = stroker.segments;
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
    fn line_to(&mut self, to: Point) {
        if let Some(way) = direction(self.at, to) {
            self.push_segment(to, [way; 2]);
        }
        self.end_step();
    }

    fn quad_to(&mut self, control: Point, to: Point) {
        let from = self.at;
        let turned = turn_angle(from, control, control, to);
        let least = (turned / self.turn).ceil();
        let tolerance = self.tolerance;
        self.way = direction(from, control);
        let line = |at, tangent| self.curve_to(at, tangent);
        flatten_quad(from, control, to, tolerance, least, line);
        self.end_step();
    }

    fn cubic_to(&mut self, controls: [Point; 2], to: Point) {
        let from = self.at;
        let [one, other] = controls;
        let turned = turn_angle(from, one, one, other) + turn_angle(one, other, other, to);
        let least = (turned / self.turn).ceil();
        let tolerance = self.tolerance;
        self.way = direction(from, one).or_else(|| direction(from, other));
        let line = |at, tangent| self.curve_to(at, tangent);
        flatten_cubic(from, controls, to, tolerance, least, line);
        self.end_step();
    }

    fn curve_to(&mut self, to: Point, tangent: Point) {
        let Some(chord) = direction(self.at, to) else {
            return;
        };
        let before = self.way.unwrap_or(chord);
        let after = direction([0.0; 2], tangent).unwrap_or(chord);
        let is_smooth = self.both_sides_go_forward(to, [before, after], chord);
        let ways = if is_smooth {
            [before, after]
        } else {
            [chord; 2]
        };
        self.push_segment(to, ways);
        self.way = Some(after);
    }

    fn both_sides_go_forward(&self, to: Point, ways: [Point; 2], chord: Point) -> bool {
        let length = (to[0] - self.at[0]).hypot(to[1] - self.at[1]);
        let turned = cross(ways[1], chord) - cross(ways[0], chord);
        self.half * turned.abs() < length && ways.iter().all(|way| dot(*way, chord) > 0.5)
    }

    fn push_segment(&mut self, to: Point, ways: [Point; 2]) {
        self.segments.push(Segment {
            from: self.at,
            to,
            ways,
            ends_at_corner: false,
        });
        self.at = to;
    }

    fn end_step(&mut self) {
        self.draws = true;
        self.way = None;
        if let Some(last) = self.segments.last_mut() {
            last.ends_at_corner = true;
        }
    }

    fn finish_subpath(&mut self, closed: bool) {
        let mut segments = mem::take(&mut self.segments);
        let draws = mem::take(&mut self.draws);
        if segments.is_empty() {
            if draws {
                self.caps(self.at, [1.0, 0.0]);
            }
        } else if self.is_dashed {
            self.dashed_line(&segments, closed);
        } else {
            self.line(&segments, closed);
        }
        segments.clear();
        self.segments = segments;
    }

    fn line(&mut self, segments: &[Segment], closed: bool) {
        let (Some(first), Some(last)) = (segments.first(), segments.last()) else {
            return;
        };
        let least = self.tolerance / self.half;
        let goes_on = |before: &Segment, after: &Segment| {
            let (before, after) = (before.ways[1], after.ways[0]);
            cross(before, after).abs() <= least && dot(before, after) > 0.0
        };
        let mut before = closed.then_some(last);
        for run in segments.chunk_by(goes_on) {
            if let Some(before) = before {
                self.join(before, &run[0]);
            }
            self.strip(run);
            before = run.last();
        }
        if !closed {
            self.cap(last.to, last.ways[1]);
            self.cap(first.from, first.ways[0].map(|side| -side));
        }
    }

    fn strip(&mut self, run: &[Segment]) {
        let half = self.half;
        let side = |segment: &Segment, left: f32| {
            let [_, way] = segment.ways;
            offset_point(segment.to, way, 0.0, left)
        };
        let begin = |left: f32| offset_point(run[0].from, run[0].ways[0], 0.0, left);
        (self.out)(PathCommand::Move(begin(half)));
        for segment in run {
            (self.out)(PathCommand::Line(side(segment, half)));
        }
        for segment in run.iter().rev() {
            (self.out)(PathCommand::Line(side(segment, -half)));
        }
        (self.out)(PathCommand::Line(begin(-half)));
        (self.out)(PathCommand::Close);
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

    fn join(&mut self, before: &Segment, after: &Segment) {
        let at = after.from;
        let (one, other) = (before.ways[1], after.ways[0]);
        let turned = cross(one, other);
        let along = dot(one, other);
        if turned == 0.0 && along > 0.0 {
            return;
        }
        let left = if turned > 0.0 { -self.half } else { self.half };
        let (one, other) = (
            offset_point(at, one, 0.0, left),
            offset_point(at, other, 0.0, left),
        );
        let (one, other) = if turned > 0.0 {
            (other, one)
        } else {
            (one, other)
        };
        match self.stroke.join {
            Join::Bevel if before.ends_at_corner => self.emit_polygon([at, one, other]),
            Join::Miter if before.ends_at_corner => {
                let reach = f32::midpoint(1.0, along).max(0.0);
                if reach * self.stroke.miter * self.stroke.miter < 1.0 {
                    return self.emit_polygon([at, one, other]);
                }
                let tip = [0, 1].map(|side| {
                    at[side] + (one[side] + other[side] - 2.0 * at[side]) / (2.0 * reach)
                });
                self.emit_polygon([at, one, tip, other]);
            }
            _ => self.pie_slice(at, one, other),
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
    fn the_next_stroke_has_the_memory_of_the_last() {
        let steps: Vec<_> = (0..200)
            .map(|at| PathCommand::Line([at as f32, (at % 2) as f32]))
            .collect();
        let mut memory = Vec::new();
        let mut places = Vec::new();
        for _ in 0..2 {
            stroke_with(&mut memory, &steps, &Stroke::new(1.0), 0.01, &mut |_| {});
            assert!(memory.is_empty());
            places.push((memory.as_ptr(), memory.capacity()));
        }
        assert!(places[0].1 >= 199);
        assert_eq!(places[0], places[1]);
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
    fn a_round_line_covers_what_is_within_half_its_width() {
        let mut state = 7_u32;
        let mut random = |most: f32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1 << 24) as f32 * most
        };
        for round in 0..120 {
            let height = [40.0, 4.0, 0.5, 0.0][round % 4];
            let mut point = || [random(40.0), random(height)];
            let mut at = point();
            let mut steps = vec![PathCommand::Move(at)];
            let mut curve = vec![at];
            for _ in 0..3 {
                let [one, other, to] = [point(), point(), point()];
                steps.push(PathCommand::Cubic([one, other, to]));
                flatten_cubic(at, [one, other], to, 1.0, 64.0, |at, _| curve.push(at));
                at = to;
            }
            let half = 0.5 + random(9.0);
            let mut rasterizer = Rasterizer::default();
            rasterizer.begin(Affine::default());
            let round_line = line(2.0 * half, Cap::Round, Join::Round);
            super::stroke_path(&steps, &round_line, 0.01, &mut |step| rasterizer.push(step));
            let mask = rasterizer.mask(4096).expect("a line");
            for (index, texel) in mask.texels.iter().enumerate() {
                let (row, column) = (index as u32 / mask.width, index as u32 % mask.width);
                let x = mask.left as f32 + column as f32 + 0.5;
                let y = mask.top as f32 + row as f32 + 0.5;
                let away = curve.iter().map(|[a, b]| (a - x).hypot(b - y));
                let away = away.fold(f32::MAX, f32::min);
                let is_right = match texel {
                    0 => away > half - 1.2,
                    255 => away < half + 1.2,
                    _ => (away - half).abs() < 1.2,
                };
                assert!(
                    is_right,
                    "{texel} at {x}, {y}, {away} away in round {round}"
                );
            }
        }
    }

    #[test]
    fn a_curve_ends_square_to_the_way_it_goes() {
        const QUARTER: &str = "M40 20A20 20 0 0 1 20 40";
        let wide = line(12.0, Cap::Butt, Join::Miter);
        let (_, [low, _]) = covered(QUARTER, wide.clone());
        assert!(low.iter().all(|side| (side - 20.0).abs() < 1e-3), "{low:?}");

        let length = std::f32::consts::FRAC_PI_4 * 20.0;
        let half = Stroke {
            dashes: vec![length, 99.0],
            ..wide
        };
        let (_, [low, high]) = covered(QUARTER, half);
        let corner = 20.0 + 26.0 * std::f32::consts::FRAC_1_SQRT_2;
        assert!((high[1] - corner).abs() < 0.02, "{high:?}, not {corner}");
        assert!((low[1] - 20.0).abs() < 1e-3, "{low:?}");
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

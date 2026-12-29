//! Paths, and how SVG writes them.

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::numbers::Reader;
use crate::raster::{flatten_cubic, flatten_quad};
use crate::{Affine, Point};

/// A command of a path, starting where the previous one ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCommand {
    Move(Point),
    Line(Point),
    Quad([Point; 2]),
    Cubic([Point; 3]),
    Close,
}

impl PathCommand {
    /// Returns it with its points where a map takes them.
    #[must_use]
    pub fn through(self, map: &Affine) -> Self {
        match self {
            Self::Move(to) => Self::Move(map.apply(to)),
            Self::Line(to) => Self::Line(map.apply(to)),
            Self::Quad(points) => Self::Quad(points.map(|point| map.apply(point))),
            Self::Cubic(points) => Self::Cubic(points.map(|point| map.apply(point))),
            Self::Close => Self::Close,
        }
    }

    pub(crate) fn points(&self) -> &[Point] {
        match self {
            Self::Move(to) | Self::Line(to) => std::slice::from_ref(to),
            Self::Quad(points) => points,
            Self::Cubic(points) => points,
            Self::Close => &[],
        }
    }
}

#[derive(Default)]
struct PathCursor {
    at: Point,
    start: Point,
    control: Option<(u8, Point)>,
}

impl PathCursor {
    fn reflected_control(&self, of: u8) -> Point {
        match self.control {
            Some((kind, control)) if kind == of => {
                [0, 1].map(|side| 2.0 * self.at[side] - control[side])
            }
            _ => self.at,
        }
    }
}

/// Parses the `d` attribute of a path, up to the first error, as SVG requires.
pub fn parse_path(data: &str, out: &mut Vec<PathCommand>) {
    let mut reader = Reader::new(data);
    let mut pen = PathCursor::default();
    let mut command = reader
        .command()
        .filter(|first| matches!(first, b'M' | b'm'));
    while let Some(now) = command {
        if parse_command(&mut reader, now, &mut pen, out).is_none() {
            return;
        }
        command = reader.command().or_else(|| {
            let again = !reader.is_at_end() && !matches!(now, b'Z' | b'z');
            again.then_some(match now {
                b'M' => b'L',
                b'm' => b'l',
                other => other,
            })
        });
    }
}

/// Tells a path as lines, with each curve in so many `parts`.
pub fn flatten_path(steps: &[PathCommand], parts: f32, mut line: impl FnMut(Point, Point)) {
    let mut start = [0.0; 2];
    let mut at = start;
    for step in steps {
        let from = at;
        let mut line_to = |to: Point| {
            line(at, to);
            at = to;
        };
        match *step {
            PathCommand::Move(to) => {
                start = to;
                at = to;
            }
            PathCommand::Line(to) => line_to(to),
            PathCommand::Quad([control, to]) => {
                flatten_quad(from, control, to, f32::INFINITY, parts, |at, _| line_to(at));
            }
            PathCommand::Cubic([one, other, to]) => {
                let controls = [one, other];
                flatten_cubic(from, controls, to, f32::INFINITY, parts, |at, _| {
                    line_to(at);
                });
            }
            PathCommand::Close => line_to(start),
        }
    }
}

fn parse_command(
    reader: &mut Reader,
    command: u8,
    pen: &mut PathCursor,
    out: &mut Vec<PathCommand>,
) -> Option<()> {
    let from = if command.is_ascii_lowercase() {
        pen.at
    } else {
        [0.0; 2]
    };
    let mut point = || {
        let [x, y] = reader.numbers()?;
        Some([from[0] + x, from[1] + y])
    };
    let kind = command.to_ascii_uppercase();
    let mut control = None;
    let step = match kind {
        b'M' => {
            pen.start = point()?;
            PathCommand::Move(pen.start)
        }
        b'L' => PathCommand::Line(point()?),
        b'H' => PathCommand::Line([from[0] + reader.number()?, pen.at[1]]),
        b'V' => PathCommand::Line([pen.at[0], from[1] + reader.number()?]),
        b'Q' | b'T' => {
            let bend = if kind == b'Q' {
                point()?
            } else {
                pen.reflected_control(b'Q')
            };
            control = Some((b'Q', bend));
            PathCommand::Quad([bend, point()?])
        }
        b'C' | b'S' => {
            let first = if kind == b'C' {
                point()?
            } else {
                pen.reflected_control(b'C')
            };
            let second = point()?;
            control = Some((b'C', second));
            PathCommand::Cubic([first, second, point()?])
        }
        b'A' => {
            let radii = reader.numbers()?;
            let turned = reader.number()?;
            let sweep = [reader.flag()?, reader.flag()?];
            let [x, y] = reader.numbers()?;
            let to = [from[0] + x, from[1] + y];
            push_arc(pen.at, radii, turned.to_radians(), sweep, to, out);
            (pen.at, pen.control) = (to, None);
            return Some(());
        }
        b'Z' => PathCommand::Close,
        _ => return None,
    };
    pen.control = control;
    pen.at = match step {
        PathCommand::Move(to)
        | PathCommand::Line(to)
        | PathCommand::Quad([_, to])
        | PathCommand::Cubic([_, _, to]) => to,
        PathCommand::Close => pen.start,
    };
    out.push(step);
    Some(())
}

fn push_arc(
    from: Point,
    radii: Point,
    turned: f32,
    [is_large, goes_on]: [bool; 2],
    to: Point,
    out: &mut Vec<PathCommand>,
) {
    let [mut across, mut down] = radii.map(f32::abs);
    if from == to {
        return;
    }
    if across == 0.0 || down == 0.0 {
        return out.push(PathCommand::Line(to));
    }
    let (sin, cos) = turned.sin_cos();
    let half = [0, 1].map(|side| (from[side] - to[side]) / 2.0);
    let flat = [cos * half[0] + sin * half[1], cos * half[1] - sin * half[0]];
    let short = (flat[0] / across).powi(2) + (flat[1] / down).powi(2);
    if short > 1.0 {
        (across, down) = (across * short.sqrt(), down * short.sqrt());
    }
    let away = (1.0 / short.min(1.0) - 1.0).max(0.0).sqrt();
    let away = if is_large == goes_on { -away } else { away };
    let center = [
        away * across * flat[1] / down,
        -away * down * flat[0] / across,
    ];
    let angle = |x: f32, y: f32| ((y - center[1]) / down).atan2((x - center[0]) / across);
    let begin = angle(flat[0], flat[1]);
    let mut turn = angle(-flat[0], -flat[1]) - begin;
    if goes_on && turn < 0.0 {
        turn += TAU;
    } else if !goes_on && turn > 0.0 {
        turn -= TAU;
    }
    let middle = [0, 1].map(|side| f32::midpoint(from[side], to[side]));
    let place = |[x, y]: Point| {
        let (x, y) = (center[0] + across * x, center[1] + down * y);
        [middle[0] + cos * x - sin * y, middle[1] + sin * x + cos * y]
    };
    let parts = (turn.abs() / FRAC_PI_2 - 1e-3).ceil().max(1.0);
    let each = turn / parts;
    let reach = 4.0 / 3.0 * (each / 4.0).tan();
    for part in 0..parts as u32 {
        let (one, other) = (begin + each * part as f32, begin + each * (part + 1) as f32);
        let ((up, on), (high, far)) = (one.sin_cos(), other.sin_cos());
        let last = part + 1 == parts as u32;
        out.push(PathCommand::Cubic([
            place([on - reach * up, up + reach * on]),
            place([far + reach * high, high - reach * far]),
            if last { to } else { place([far, high]) },
        ]));
    }
}

pub fn push_ellipse([x, y]: Point, [across, down]: Point, out: &mut Vec<PathCommand>) {
    let right = [x + across, y];
    out.push(PathCommand::Move(right));
    let left = [x - across, y];
    push_arc(right, [across, down], 0.0, [false, true], left, out);
    push_arc(left, [across, down], 0.0, [false, true], right, out);
    out.push(PathCommand::Close);
}

/// Adds a box whose corners are quarters of an ellipse with the radii of `round`.
pub fn push_rect([x, y]: Point, [width, height]: Point, round: Point, out: &mut Vec<PathCommand>) {
    let [across, down] = [round[0].min(width / 2.0), round[1].min(height / 2.0)];
    let (right, bottom) = (x + width, y + height);
    if across <= 0.0 || down <= 0.0 {
        out.push(PathCommand::Move([x, y]));
        out.extend([[right, y], [right, bottom], [x, bottom]].map(PathCommand::Line));
        return out.push(PathCommand::Close);
    }
    let sides = [
        ([x + across, y], [right - across, y]),
        ([right, y + down], [right, bottom - down]),
        ([right - across, bottom], [x + across, bottom]),
        ([x, bottom - down], [x, y + down]),
    ];
    out.push(PathCommand::Move(sides[0].0));
    for (at, (_, end)) in sides.iter().enumerate() {
        out.push(PathCommand::Line(*end));
        let next = sides[(at + 1) % 4].0;
        push_arc(*end, [across, down], 0.0, [false, true], next, out);
    }
    out.push(PathCommand::Close);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(data: &str) -> Vec<PathCommand> {
        let mut steps = Vec::new();
        parse_path(data, &mut steps);
        steps
    }

    #[test]
    fn a_letter_goes_for_every_number_after_it() {
        let lines = [
            PathCommand::Move([1.0, 2.0]),
            PathCommand::Line([3.0, 4.0]),
            PathCommand::Line([3.0, 9.0]),
            PathCommand::Line([0.0, 9.0]),
            PathCommand::Close,
        ];
        assert_eq!(read("M1 2 3 4V9H0Z"), lines);
        assert_eq!(read("m1,2,2 2v5h-3z"), lines);
        let after = read("m1 1h2zl1 0");
        assert_eq!(
            after[3..],
            [PathCommand::Line([2.0, 1.0])],
            "from where it began"
        );
    }

    #[test]
    fn a_smooth_curve_goes_on_as_the_last_one_ended() {
        let steps = read("M0 0C0 1 1 2 2 2S4 3 4 4T6 6Q7 7 8 6t2 0");
        assert_eq!(
            steps[2],
            PathCommand::Cubic([[3.0, 2.0], [4.0, 3.0], [4.0, 4.0]])
        );
        assert_eq!(
            steps[3],
            PathCommand::Quad([[4.0, 4.0], [6.0, 6.0]]),
            "after no Q"
        );
        assert_eq!(steps[5], PathCommand::Quad([[9.0, 5.0], [10.0, 6.0]]));
    }

    #[test]
    fn a_path_is_read_up_to_what_is_none() {
        assert_eq!(read("L1 1"), []);
        assert_eq!(read("M1 1 2"), [PathCommand::Move([1.0, 1.0])]);
        assert_eq!(read("M1 1X2 2L3 3"), [PathCommand::Move([1.0, 1.0])]);
        assert_eq!(read(""), []);
    }

    fn sample_points(steps: &[PathCommand]) -> Vec<Point> {
        let mut at = [0.0; 2];
        let mut points = Vec::new();
        for step in steps {
            let (controls, to) = match *step {
                PathCommand::Move(to) => {
                    at = to;
                    continue;
                }
                PathCommand::Cubic([one, other, to]) => ([one, other], to),
                other => panic!("{other:?} is no curve"),
            };
            for part in [0.0, 0.25, 0.5, 0.75, 1.0_f32] {
                let rest = 1.0 - part;
                points.push([0, 1].map(|side| {
                    rest.powi(3) * at[side]
                        + 3.0 * rest.powi(2) * part * controls[0][side]
                        + 3.0 * rest * part.powi(2) * controls[1][side]
                        + part.powi(3) * to[side]
                }));
            }
            at = to;
        }
        points
    }

    #[test]
    fn an_arc_stays_on_its_ellipse_and_goes_the_way_it_is_told() {
        for (flags, center, curves) in [
            ("0 0", [10.0, 10.0], 1),
            ("0 1", [0.0, 0.0], 1),
            ("1 0", [0.0, 0.0], 3),
            ("1 1", [10.0, 10.0], 3),
        ] {
            let steps = read(&format!("M10 0A10 10 0 {flags} 0 10"));
            assert_eq!(steps.len(), 1 + curves, "{flags}");
            for [x, y] in sample_points(&steps) {
                let away = (x - center[0]).hypot(y - center[1]);
                assert!((away - 10.0).abs() < 0.01, "{flags}: {away} at {x}, {y}");
            }
        }
        let squeezed = sample_points(&read("M-3 0A3 2 0 0 1 3 0"));
        assert!(squeezed.iter().all(|[_, y]| *y <= 1e-4), "over the top");
        let on = squeezed
            .iter()
            .map(|[x, y]| (x / 3.0).powi(2) + (y / 2.0).powi(2));
        assert!(on.into_iter().all(|on| (on - 1.0).abs() < 0.01));
    }

    #[test]
    fn an_arc_too_short_for_its_ends_grows_and_a_flat_one_is_a_line() {
        let grown = sample_points(&read("M0 0A1 1 0 0 1 10 0"));
        assert!(
            grown
                .iter()
                .all(|[x, y]| ((x - 5.0).hypot(*y) - 5.0).abs() < 0.01)
        );
        let flat = [PathCommand::Move([0.0; 2]), PathCommand::Line([5.0, 5.0])];
        assert_eq!(read("M0 0A0 4 0 0 1 5 5"), flat);
        assert_eq!(read("M2 2A4 4 0 1 1 2 2"), [PathCommand::Move([2.0, 2.0])]);
        let turned = sample_points(&read("M0 0A8 4 90 0 1 0 16"));
        let right = turned.iter().map(|[x, _]| *x).fold(0.0, f32::max);
        assert!((right - 4.0).abs() < 0.01, "a quarter turn: {right}");
    }
}

//! Bézier outlines, as corners with their control points.

use aratu_vector::{Affine, PathCommand, Point};

const PARTS_TO_MEASURE: usize = 16;
const TOO_CLOSE_TO_TELL: f32 = 1e-4;

// The control points are absolute. In a file they are relative to the corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Corner {
    pub(crate) at: Point,
    pub(crate) before: Point,
    pub(crate) after: Point,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Bezier {
    pub(crate) corners: Vec<Corner>,
    pub(crate) is_closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Segment(pub(crate) [Point; 4]);

pub(crate) fn mix(from: Point, to: Point, part: f32) -> Point {
    [0, 1].map(|side| from[side] + (to[side] - from[side]) * part)
}

pub(crate) fn distance(from: Point, to: Point) -> f32 {
    (to[0] - from[0]).hypot(to[1] - from[1])
}

impl Corner {
    pub(crate) fn sharp(at: Point) -> Self {
        Self {
            at,
            before: at,
            after: at,
        }
    }

    pub(crate) fn is_sharp(&self) -> bool {
        self.before == self.at && self.after == self.at
    }
}

impl Segment {
    pub(crate) fn is_straight(&self) -> bool {
        let [from, one, other, to] = self.0;
        one == from && other == to
    }

    pub(crate) fn at(&self, part: f32) -> Point {
        let [from, one, other, to] = self.0;
        let left = 1.0 - part;
        let shares = [
            left * left * left,
            3.0 * left * left * part,
            3.0 * left * part * part,
            part * part * part,
        ];
        [0, 1].map(|side| {
            from[side] * shares[0]
                + one[side] * shares[1]
                + other[side] * shares[2]
                + to[side] * shares[3]
        })
    }

    pub(crate) fn lengths(&self) -> [f32; PARTS_TO_MEASURE] {
        let mut from = self.0[0];
        let mut length = 0.0;
        std::array::from_fn(|at| {
            let to = self.at((at + 1) as f32 / PARTS_TO_MEASURE as f32);
            length += distance(from, to);
            from = to;
            length
        })
    }

    pub(crate) fn length(&self) -> f32 {
        if self.is_straight() {
            return distance(self.0[0], self.0[3]);
        }
        self.lengths()[PARTS_TO_MEASURE - 1]
    }

    pub(crate) fn part_at(&self, along: f32) -> f32 {
        if self.is_straight() {
            let length = self.length();
            return if length > 0.0 { along / length } else { 0.0 }.clamp(0.0, 1.0);
        }
        part_at(&self.lengths(), along)
    }

    pub(crate) fn between(&self, from: f32, to: f32) -> Self {
        if self.is_straight() {
            let [start, .., end] = self.0;
            let ends = [mix(start, end, from), mix(start, end, to)];
            return Self([ends[0], ends[0], ends[1], ends[1]]);
        }
        let left = if from < 1.0 {
            (to - from) / (1.0 - from)
        } else {
            0.0
        };
        self.split(from)[1].split(left)[0]
    }

    fn split(&self, part: f32) -> [Self; 2] {
        let [a, b, c, d] = self.0;
        let (ab, bc, cd) = (mix(a, b, part), mix(b, c, part), mix(c, d, part));
        let (first, second) = (mix(ab, bc, part), mix(bc, cd, part));
        let middle = mix(first, second, part);
        [Self([a, ab, first, middle]), Self([middle, second, cd, d])]
    }
}

pub(crate) fn part_at(lengths: &[f32; PARTS_TO_MEASURE], along: f32) -> f32 {
    let after = lengths.partition_point(|length| *length < along);
    let Some(length) = lengths.get(after) else {
        return 1.0;
    };
    let before = after.checked_sub(1).map_or(0.0, |before| lengths[before]);
    let within = if *length > before {
        (along - before) / (length - before)
    } else {
        0.0
    };
    (after as f32 + within.clamp(0.0, 1.0)) / PARTS_TO_MEASURE as f32
}

impl Bezier {
    pub(crate) fn all_of(steps: &[PathCommand]) -> Vec<Self> {
        let mut all: Vec<Self> = Vec::new();
        for step in steps {
            let now = all.last_mut().and_then(|outline| outline.corners.last());
            let now = now.map(|corner| corner.at);
            let segment = match (*step, now) {
                (PathCommand::Move(at), _) | (PathCommand::Line(at), None) => {
                    all.push(Self {
                        corners: vec![Corner::sharp(at)],
                        is_closed: false,
                    });
                    continue;
                }
                (PathCommand::Line(to), Some(from)) => Segment([from, from, to, to]),
                (PathCommand::Quad([control, to]), Some(from)) => {
                    let toward = |end: Point| mix(end, control, 2.0 / 3.0);
                    Segment([from, toward(from), toward(to), to])
                }
                (PathCommand::Cubic([one, other, to]), Some(from)) => {
                    Segment([from, one, other, to])
                }
                (PathCommand::Close, _) => {
                    if let Some(outline) = all.last_mut() {
                        outline.is_closed = true;
                    }
                    continue;
                }
                (PathCommand::Quad(_) | PathCommand::Cubic(_), None) => continue,
            };
            if let Some(outline) = all.last_mut() {
                outline.go_on(segment);
            }
        }
        all
    }

    pub(crate) fn segments(&self) -> impl Iterator<Item = Segment> {
        let all = self.corners.iter().zip(self.corners.iter().skip(1));
        let last = self.corners.last().zip(self.corners.first());
        let last = last.filter(|_| self.is_closed);
        let segment =
            |(from, to): (&Corner, &Corner)| Segment([from.at, from.after, to.before, to.at]);
        all.chain(last).map(segment)
    }

    pub(crate) fn reversed(mut self) -> Self {
        if self.is_closed && !self.corners.is_empty() {
            self.corners[1..].reverse();
        } else {
            self.corners.reverse();
        }
        for corner in &mut self.corners {
            std::mem::swap(&mut corner.before, &mut corner.after);
        }
        self
    }

    pub(crate) fn go_on(&mut self, segment: Segment) {
        let [from, one, other, to] = segment.0;
        match self.corners.last_mut() {
            Some(last) if distance(last.at, from) < TOO_CLOSE_TO_TELL => last.after = one,
            _ => self.corners.push(Corner {
                at: from,
                before: from,
                after: one,
            }),
        }
        self.corners.push(Corner {
            at: to,
            before: other,
            after: to,
        });
    }

    pub(crate) fn draw(&self, map: &Affine, steps: &mut Vec<PathCommand>) {
        let Some(first) = self.corners.first() else {
            return;
        };
        steps.reserve(self.corners.len() + 2);
        steps.push(PathCommand::Move(map.apply(first.at)));
        for segment in self.segments() {
            let [_, one, other, to] = segment.0;
            steps.push(if segment.is_straight() {
                PathCommand::Line(map.apply(to))
            } else {
                PathCommand::Cubic([one, other, to].map(|point| map.apply(point)))
            });
        }
        if self.is_closed {
            steps.push(PathCommand::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arch() -> Segment {
        Segment([[0.0, 0.0], [0.0, 40.0], [60.0, 40.0], [60.0, 0.0]])
    }

    #[test]
    fn a_curve_is_cut_where_it_is_so_long() {
        let whole = arch().length();
        for share in [0.1, 0.5, 0.83] {
            let part = arch().part_at(whole * share);
            let cut = arch().between(0.0, part).length();
            assert!((cut / whole - share).abs() < 0.005, "{cut} of {whole}");
        }
        let middle = arch().between(0.25, 0.75);
        assert_eq!(middle.0[0], arch().at(0.25));
        let end = distance(middle.0[3], arch().at(0.75));
        assert!(end < 1e-4, "{end} away");
    }

    #[test]
    fn a_line_goes_back_the_way_it_came() {
        let corner = |x: f32| Corner {
            at: [x, 0.0],
            before: [x - 1.0, 2.0],
            after: [x + 1.0, -2.0],
        };
        for is_closed in [false, true] {
            let there = Bezier {
                corners: [0.0, 10.0, 20.0].map(corner).into(),
                is_closed,
            };
            let mut back: Vec<_> = there.clone().reversed().segments().collect();
            for segment in &mut back {
                segment.0.reverse();
            }
            back.reverse();
            assert_eq!(back, there.segments().collect::<Vec<_>>(), "{is_closed}");
            assert_eq!(there.clone().reversed().reversed(), there);
        }
    }
}

//! Colors that change from place to place: along a line, out of a circle or around a point.

use crate::Point;

/// Red, green, blue and alpha from 0 to 1, the first three already times the last.
pub type Color = [f32; 4];

/// What there is past the ends of a line of colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spread {
    #[default]
    Pad,
    Repeat,
    Reflect,
}

/// Colors in order along a line, each at a place from 0 to 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorLine {
    pub stops: Vec<(f32, Color)>,
    pub spread: Spread,
}

impl ColorLine {
    pub fn at(&self, at: f32) -> Color {
        let at = match self.spread {
            Spread::Repeat => at.rem_euclid(1.0),
            Spread::Reflect => 1.0 - (at.rem_euclid(2.0) - 1.0).abs(),
            Spread::Pad => at.clamp(0.0, 1.0),
        };
        let after = self.stops.partition_point(|(place, _)| *place <= at);
        let last = self.stops.last().map_or([0.0; 4], |(_, color)| *color);
        let Some((high, to)) = self.stops.get(after) else {
            return last;
        };
        let (low, from) = &self.stops[after.saturating_sub(1)];
        let part = match high > low {
            true => ((at - low) / (high - low)).clamp(0.0, 1.0),
            false => 1.0,
        };
        std::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * part)
    }
}

/// Tells the color of any point, in the units its own places are in.
#[derive(Clone, Debug, PartialEq)]
pub enum Shader {
    Solid(Color),
    Linear {
        from: Point,
        slope: Point,
        line: ColorLine,
    },
    Radial {
        circles: [(Point, f32); 2],
        line: ColorLine,
    },
    Sweep {
        center: Point,
        start: f32,
        turn: f32,
        line: ColorLine,
    },
}

impl Shader {
    /// Colors from a point to another; `None` when the two are one.
    pub fn linear(from: Point, to: Point, line: ColorLine) -> Option<Self> {
        let way = [to[0] - from[0], to[1] - from[1]];
        let length = way[0] * way[0] + way[1] * way[1];
        (length > 0.0).then(|| Self::Linear {
            from,
            slope: way.map(|side| side / length),
            line,
        })
    }

    pub fn at(&self, [x, y]: Point) -> Color {
        match self {
            Self::Solid(color) => *color,
            Self::Linear { from, slope, line } => {
                line.at((x - from[0]) * slope[0] + (y - from[1]) * slope[1])
            }
            Self::Radial { circles, line } => {
                along(circles, [x, y]).map_or([0.0; 4], |at| line.at(at))
            }
            Self::Sweep {
                center,
                start,
                turn,
                line,
            } => {
                let angle = (center[1] - y).atan2(x - center[0]).to_degrees();
                let angle = angle.rem_euclid(360.0);
                match *turn {
                    0.0 => line.at(if angle < *start { 0.0 } else { 1.0 }),
                    turn => line.at((angle - start) / turn),
                }
            }
        }
    }
}

/// Where between two circles the larger one through a point is; `None` for none.
fn along([(c0, r0), (c1, r1)]: &[(Point, f32); 2], [x, y]: Point) -> Option<f32> {
    let (dx, dy, dr) = (c1[0] - c0[0], c1[1] - c0[1], r1 - r0);
    let (px, py) = (x - c0[0], y - c0[1]);
    let a = dx * dx + dy * dy - dr * dr;
    let b = px * dx + py * dy + r0 * dr;
    let c = px * px + py * py - r0 * r0;
    let fits = |at: f32| (r0 + at * dr >= 0.0).then_some(at);
    if a.abs() <= f32::EPSILON * dr * dr {
        return (b != 0.0).then(|| c / (2.0 * b)).and_then(fits);
    }
    let root = b * b - a * c;
    if root < 0.0 {
        return None;
    }
    let root = root.sqrt();
    let (first, second) = ((b + root) / a, (b - root) / a);
    fits(first.max(second)).or_else(|| fits(first.min(second)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = [1.0, 0.0, 0.0, 1.0];
    const BLUE: Color = [0.0, 0.0, 1.0, 1.0];

    fn line(spread: Spread) -> ColorLine {
        ColorLine {
            stops: vec![(0.0, RED), (1.0, BLUE)],
            spread,
        }
    }

    fn near(found: Color, wanted: Color) -> bool {
        let both = found.iter().zip(wanted);
        both.into_iter()
            .all(|(found, wanted)| (found - wanted).abs() < 1e-4)
    }

    #[test]
    fn a_repeated_and_a_reflected_line_wrap_past_their_ends() {
        assert!(near(line(Spread::Pad).at(1.25), BLUE));
        assert!(near(line(Spread::Pad).at(-3.0), RED));
        assert!(near(line(Spread::Repeat).at(1.25), [0.75, 0.0, 0.25, 1.0]));
        assert!(near(line(Spread::Reflect).at(1.25), [0.25, 0.0, 0.75, 1.0]));
        assert!(near(
            line(Spread::Reflect).at(-0.25),
            [0.75, 0.0, 0.25, 1.0]
        ));
    }

    #[test]
    fn a_line_holds_its_ends_and_jumps_where_two_stops_are_one() {
        let jump = ColorLine {
            stops: vec![(0.25, RED), (0.5, RED), (0.5, BLUE), (0.75, BLUE)],
            spread: Spread::Pad,
        };
        assert_eq!([0.0, 0.49].map(|at| jump.at(at)), [RED; 2]);
        assert_eq!([0.5, 1.0].map(|at| jump.at(at)), [BLUE; 2]);
        assert_eq!(ColorLine::default().at(0.5), [0.0; 4]);
    }

    #[test]
    fn colors_go_along_a_line_and_out_of_a_circle() {
        let across = Shader::linear([2.0, 0.0], [6.0, 0.0], line(Spread::Pad));
        let across = across.expect("two points");
        assert!(near(across.at([4.0, 99.0]), [0.5, 0.0, 0.5, 1.0]));
        assert!(Shader::linear([1.0; 2], [1.0; 2], line(Spread::Pad)).is_none());

        let out = Shader::Radial {
            circles: [([5.0, 5.0], 0.0), ([5.0, 5.0], 4.0)],
            line: line(Spread::Pad),
        };
        assert!(near(out.at([5.0, 6.0]), [0.75, 0.0, 0.25, 1.0]));
        assert!(near(out.at([0.0, 0.0]), BLUE));
    }
}

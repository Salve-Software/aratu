//! What a shape is filled with: linear, radial and conic gradients, and pictures.

use std::sync::Arc;

use crate::{Affine, Point};

/// Red, green, blue and alpha from 0 to 1, premultiplied.
pub type Color = [f32; 4];

/// What a gradient paints beyond its ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spread {
    #[default]
    Pad,
    Repeat,
    Reflect,
}

/// The color stops of a gradient, at positions from 0 to 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorStops {
    pub stops: Vec<(f32, Color)>,
    pub spread: Spread,
}

impl ColorStops {
    pub(crate) fn spread(&self, at: f32) -> f32 {
        match self.spread {
            Spread::Repeat => at.rem_euclid(1.0),
            Spread::Reflect => 1.0 - (at.rem_euclid(2.0) - 1.0).abs(),
            Spread::Pad => at.clamp(0.0, 1.0),
        }
    }

    pub fn color_at(&self, at: f32) -> Color {
        let at = self.spread(at);
        let after = self.stops.partition_point(|(place, _)| *place <= at);
        let last = self.stops.last().map_or([0.0; 4], |(_, color)| *color);
        let Some((high, to)) = self.stops.get(after) else {
            return last;
        };
        let (low, from) = &self.stops[after.saturating_sub(1)];
        let part = if high > low {
            ((at - low) / (high - low)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        std::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * part)
    }
}

/// Computes the color of each point.
#[derive(Clone, Debug, PartialEq)]
pub enum Shader {
    Solid(Color),
    Linear {
        from: Point,
        slope: Point,
        line: ColorStops,
    },
    Radial {
        circles: [(Point, f32); 2],
        line: ColorStops,
    },
    Sweep {
        center: Point,
        start: f32,
        turn: f32,
        line: ColorStops,
    },
    /// Rows of premultiplied RGBA, with a unit for each texel, which are smooth in between.
    Picture {
        size: [u32; 2],
        texels: Arc<Vec<u8>>,
    },
}

impl Shader {
    /// Returns `None` when both points are the same.
    pub fn linear(from: Point, to: Point, line: ColorStops) -> Option<Self> {
        let way = [to[0] - from[0], to[1] - from[1]];
        let length = way[0] * way[0] + way[1] * way[1];
        (length > 0.0).then(|| Self::Linear {
            from,
            slope: way.map(|side| side / length),
            line,
        })
    }

    pub fn color_at(&self, at: Point) -> Color {
        match (self, self.line()) {
            (Self::Solid(color), _) => *color,
            (Self::Picture { size, texels }, _) => picture_color(*size, texels, at),
            (_, None) => [0.0; 4],
            (_, Some(line)) => (self.position_at(at)).map_or([0.0; 4], |at| line.color_at(at)),
        }
    }

    // Whether nothing behind it shows through, at any point.
    pub(crate) fn is_opaque(&self) -> bool {
        let is_everywhere = match self {
            Self::Radial { circles, .. } => {
                let [([left, top], inner), ([x, y], outer)] = *circles;
                (x - left).hypot(y - top) + inner < outer
            }
            Self::Solid(_) | Self::Linear { .. } | Self::Sweep { .. } => true,
            Self::Picture { .. } => false,
        };
        let is_whole = |[.., alpha]: Color| alpha >= 1.0;
        is_everywhere
            && match (self, self.line()) {
                (Self::Solid(color), _) => is_whole(*color),
                (_, Some(line)) => {
                    let mut stops = line.stops.iter();
                    stops.len() > 0 && stops.all(|(_, color)| is_whole(*color))
                }
                (_, None) => false,
            }
    }

    pub(crate) fn line(&self) -> Option<&ColorStops> {
        match self {
            Self::Solid(_) | Self::Picture { .. } => None,
            Self::Linear { line, .. } | Self::Radial { line, .. } | Self::Sweep { line, .. } => {
                Some(line)
            }
        }
    }

    pub(crate) fn position_at(&self, [x, y]: Point) -> Option<f32> {
        match self {
            Self::Solid(_) | Self::Picture { .. } => None,
            Self::Linear { from, slope, .. } => {
                Some((x - from[0]) * slope[0] + (y - from[1]) * slope[1])
            }
            Self::Radial { circles, .. } => radial_position(circles, [x, y]),
            Self::Sweep {
                center,
                start,
                turn,
                ..
            } => {
                let angle = (center[1] - y).atan2(x - center[0]).to_degrees();
                let angle = angle.rem_euclid(360.0);
                Some(match *turn {
                    0.0 => f32::from(angle >= *start),
                    turn => (angle - start) / turn,
                })
            }
        }
    }

    // How far the position goes for each unit across and down, if it is the same everywhere.
    pub(crate) fn slope_through(&self, map: &Affine) -> Option<[f32; 2]> {
        let [a, b, c, d, ..] = map.0;
        match self {
            Self::Solid(_) => Some([0.0; 2]),
            Self::Linear { slope, .. } => {
                Some([a * slope[0] + b * slope[1], c * slope[0] + d * slope[1]])
            }
            Self::Radial { .. } | Self::Sweep { .. } | Self::Picture { .. } => None,
        }
    }
}

fn picture_color(size: [u32; 2], texels: &[u8], at: Point) -> Color {
    let sides = [0, 1].map(|axis| {
        let last = size[axis] as f32 - 1.0;
        let from_center = (at[axis] - 0.5).clamp(0.0, last.max(0.0));
        let first = from_center as usize;
        (first, (first + 1).min(last as usize), from_center.fract())
    });
    let [(left, right, across), (top, bottom, down)] = sides;
    let texel = |x: usize, y: usize| -> [f32; 4] {
        let at = (y * size[0] as usize + x) * 4;
        let texel = texels.get(at..at + 4);
        std::array::from_fn(|channel| texel.map_or(0.0, |texel| f32::from(texel[channel])))
    };
    let rows = [top, bottom].map(|y| (texel(left, y), texel(right, y)));
    std::array::from_fn(|channel| {
        let mix = |from: f32, to: f32, part: f32| from + (to - from) * part;
        let [over, under] = rows.map(|(one, other)| mix(one[channel], other[channel], across));
        mix(over, under, down) / 255.0
    })
}

fn radial_position([(c0, r0), (c1, r1)]: &[(Point, f32); 2], [x, y]: Point) -> Option<f32> {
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

    fn line(spread: Spread) -> ColorStops {
        ColorStops {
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
        assert!(near(line(Spread::Pad).color_at(1.25), BLUE));
        assert!(near(line(Spread::Pad).color_at(-3.0), RED));
        assert!(near(
            line(Spread::Repeat).color_at(1.25),
            [0.75, 0.0, 0.25, 1.0]
        ));
        assert!(near(
            line(Spread::Reflect).color_at(1.25),
            [0.25, 0.0, 0.75, 1.0]
        ));
        assert!(near(
            line(Spread::Reflect).color_at(-0.25),
            [0.75, 0.0, 0.25, 1.0]
        ));
    }

    #[test]
    fn a_line_holds_its_ends_and_jumps_where_two_stops_are_one() {
        let jump = ColorStops {
            stops: vec![(0.25, RED), (0.5, RED), (0.5, BLUE), (0.75, BLUE)],
            spread: Spread::Pad,
        };
        assert_eq!([0.0, 0.49].map(|at| jump.color_at(at)), [RED; 2]);
        assert_eq!([0.5, 1.0].map(|at| jump.color_at(at)), [BLUE; 2]);
        assert_eq!(ColorStops::default().color_at(0.5), [0.0; 4]);
    }

    #[test]
    fn a_picture_has_its_colors_in_the_middle_of_each_texel() {
        let texels = Arc::new([[255, 0, 0, 255], [0, 0, 255, 255]].concat());
        let picture = Shader::Picture {
            size: [2, 1],
            texels,
        };
        assert!(near(picture.color_at([0.5, 0.5]), RED));
        assert!(near(picture.color_at([1.0, 0.1]), [0.5, 0.0, 0.5, 1.0]));
        assert!(near(picture.color_at([9.0, -9.0]), BLUE));
    }

    #[test]
    fn colors_go_along_a_line_and_out_of_a_circle() {
        let across = Shader::linear([2.0, 0.0], [6.0, 0.0], line(Spread::Pad));
        let across = across.expect("two points");
        assert!(near(across.color_at([4.0, 99.0]), [0.5, 0.0, 0.5, 1.0]));
        assert!(Shader::linear([1.0; 2], [1.0; 2], line(Spread::Pad)).is_none());

        let out = Shader::Radial {
            circles: [([5.0, 5.0], 0.0), ([5.0, 5.0], 4.0)],
            line: line(Spread::Pad),
        };
        assert!(near(out.color_at([5.0, 6.0]), [0.75, 0.0, 0.25, 1.0]));
        assert!(near(out.color_at([0.0, 0.0]), BLUE));
    }
}

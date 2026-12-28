//! Colors that follow each other along a line.

use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};

use crate::{QuadStyle, Rgba};

/// A color of a gradient. Those with no place are evenly between the others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorStop {
    pub color: Rgba,
    /// From 0, where the gradient starts, to 1, where it ends.
    pub place: Option<f32>,
}

impl From<Rgba> for ColorStop {
    fn from(color: Rgba) -> Self {
        Self { color, place: None }
    }
}

impl From<(f32, Rgba)> for ColorStop {
    fn from((place, color): (f32, Rgba)) -> Self {
        let place = Some(place);
        Self { color, place }
    }
}

/// A linear gradient, from the top to the bottom by default. Colors are mixed as in CSS: one that
/// fades into `Rgba::TRANSPARENT` keeps its hue.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient(Kind);

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Simple { ends: [Rgba; 2], radians: f32 },
    Rich(Arc<Rich>),
}

#[derive(Clone, Debug, PartialEq)]
struct Rich {
    stops: Vec<(f32, Rgba)>,
    way: Way,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Angle(f32),
    Between([[f32; 2]; 2]),
    StretchedBetween([[f32; 2]; 2]),
}

/// How far along a gradient the points of a box are: its top left corner, and how much farther than
/// it the corners beside it and below it are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Along {
    pub corner: f32,
    pub across: f32,
    pub down: f32,
}

impl Along {
    const PAST_THE_END: Self = Self {
        corner: 1.0,
        across: 0.0,
        down: 0.0,
    };

    /// Returns how far along a point is, given in parts of the box.
    pub fn at(&self, [x, y]: [f32; 2]) -> f32 {
        self.corner + self.across * x + self.down * y
    }
}

const FROM_CORNER_TO_CORNER: f32 = 0.0;
const STRAIGHT: f32 = 1.0;
const STRETCHED: f32 = 2.0;

// What the shader of the pictures reads, and does the same with.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Line {
    point: [f32; 2],
    change: [f32; 2],
    at_point: f32,
    kind: f32,
}

impl Line {
    pub(crate) fn numbers(&self) -> &[f32] {
        bytemuck::cast_slice(std::slice::from_ref(self))
    }

    pub(crate) fn along(self, [width, height]: [f32; 2]) -> Along {
        let [across, down] = self.change;
        let scaled = [across * width, down * height];
        let square = |[x, y]: [f32; 2]| x * x + y * y;
        let (change, length) = if self.kind == FROM_CORNER_TO_CORNER {
            (scaled, scaled[0].abs() + scaled[1].abs())
        } else if self.kind == STRAIGHT {
            ([scaled[0] * width, scaled[1] * height], square(scaled))
        } else {
            (self.change, square(self.change))
        };
        if length <= 0.0 {
            return Along::PAST_THE_END;
        }
        let [across, down] = change.map(|side| side / length);
        let [x, y] = self.point;
        Along {
            corner: self.at_point - across * x - down * y,
            across,
            down,
        }
    }
}

impl From<Way> for Line {
    fn from(way: Way) -> Self {
        let (kind, [start, end]) = match way {
            Way::Angle(radians) => {
                let (across, up) = radians.sin_cos();
                return Self {
                    point: [0.5; 2],
                    change: [across, -up],
                    at_point: 0.5,
                    kind: FROM_CORNER_TO_CORNER,
                };
            }
            Way::Between(ends) => (STRAIGHT, ends),
            Way::StretchedBetween(ends) => (STRETCHED, ends),
        };
        Self {
            point: start,
            change: [end[0] - start[0], end[1] - start[1]],
            at_point: 0.0,
            kind,
        }
    }
}

// Of a line from one side of the box to the one across it, which is at right angles to both.
fn angle_across(start: [f32; 2], end: [f32; 2]) -> Option<f32> {
    match (start, end) {
        ([from, 0.0], [to, 1.0]) if from == to => Some(PI),
        ([from, 1.0], [to, 0.0]) if from == to => Some(0.0),
        ([0.0, from], [1.0, to]) if from == to => Some(FRAC_PI_2),
        ([1.0, from], [0.0, to]) if from == to => Some(3.0 * FRAC_PI_2),
        _ => None,
    }
}

// As in CSS: none is before the one that it follows.
fn placed(stops: &[ColorStop]) -> Vec<(f32, Rgba)> {
    let mut placed: Vec<_> = stops.iter().map(|stop| (0.0, stop.color)).collect();
    let (mut last, mut least) = (0, 0.0_f32);
    for (at, stop) in stops.iter().enumerate() {
        let place = match stop.place {
            None if at == 0 => 0.0,
            None if at == stops.len() - 1 => 1.0,
            None => continue,
            Some(place) => place.max(least).min(1.0),
        };
        for (step, stop) in placed[last..at].iter_mut().enumerate().skip(1) {
            stop.0 = least + (place - least) * step as f32 / (at - last) as f32;
        }
        placed[at].0 = place;
        (last, least) = (at, place);
    }
    placed
}

impl Default for Gradient {
    fn default() -> Self {
        Self::new([Rgba::TRANSPARENT; 2])
    }
}

impl Gradient {
    /// Spreads the colors evenly, or puts those that come with a place there, as in
    /// `[(0.0, SKY), (0.7, SAND), (1.0, SEA)]`.
    pub fn new(stops: impl IntoIterator<Item = impl Into<ColorStop>>) -> Self {
        let mut stops = stops.into_iter().map(Into::into);
        let first: [Option<ColorStop>; 3] = std::array::from_fn(|_| stops.next());
        let ends = first.map(|stop| stop.map(|ColorStop { color, place }| (place, color)));
        if let [
            Some((None | Some(0.0), from)),
            Some((None | Some(1.0), to)),
            None,
        ] = ends
        {
            return Self(Kind::Simple {
                ends: [from, to],
                radians: PI,
            });
        }
        let stops: Vec<ColorStop> = first.into_iter().flatten().chain(stops).collect();
        let (stops, way) = (placed(&stops), Way::Angle(PI));
        Self(Kind::Rich(Arc::new(Rich { stops, way })))
    }

    /// Goes at an angle from the way up, clockwise: at 0 to the top, and from corner to corner in
    /// between, as in CSS.
    pub fn angle(self, radians: f32) -> Self {
        match self.0 {
            Kind::Simple { ends, .. } => Self(Kind::Simple { ends, radians }),
            Kind::Rich(_) => self.along_a(Way::Angle(radians)),
        }
    }

    /// Goes from one point of the box to another. `[0.0, 0.0]` is its top left corner, and
    /// `[1.0, 1.0]` its bottom right one.
    pub fn between(self, start: [f32; 2], end: [f32; 2]) -> Self {
        self.along_a_line(start, end, Way::Between)
    }

    /// Goes from one point to another in a square, which is then stretched into the box, as in a
    /// `CAGradientLayer`.
    pub fn stretched_between(self, start: [f32; 2], end: [f32; 2]) -> Self {
        self.along_a_line(start, end, Way::StretchedBetween)
    }

    fn along_a_line(self, start: [f32; 2], end: [f32; 2], way: fn([[f32; 2]; 2]) -> Way) -> Self {
        match angle_across(start, end) {
            Some(radians) => self.angle(radians),
            None => self.along_a(way([start, end])),
        }
    }

    fn along_a(self, way: Way) -> Self {
        let stops = match self.0 {
            Kind::Simple {
                ends: [from, to], ..
            } => vec![(0.0, from), (1.0, to)],
            Kind::Rich(rich) => Arc::unwrap_or_clone(rich).stops,
        };
        Self(Kind::Rich(Arc::new(Rich { stops, way })))
    }

    /// The same colors, from the left where they went from the right.
    #[must_use]
    pub fn mirrored(&self) -> Self {
        let turned = |[start, end]: [[f32; 2]; 2]| [start, end].map(|[x, y]| [1.0 - x, y]);
        match &self.0 {
            Kind::Simple { ends, radians } => Self(Kind::Simple {
                ends: *ends,
                radians: -radians,
            }),
            Kind::Rich(rich) => Self(Kind::Rich(Arc::new(Rich {
                stops: rich.stops.clone(),
                way: match rich.way {
                    Way::Angle(radians) => Way::Angle(-radians),
                    Way::Between(ends) => Way::Between(turned(ends)),
                    Way::StretchedBetween(ends) => Way::StretchedBetween(turned(ends)),
                },
            }))),
        }
    }

    /// Iterates over the colors, each with its place from 0 to 1.
    pub fn stops(&self) -> impl Iterator<Item = (f32, Rgba)> + '_ {
        let (two, many) = match &self.0 {
            Kind::Simple {
                ends: [from, to], ..
            } => (Some([(0.0, *from), (1.0, *to)]), &[][..]),
            Kind::Rich(rich) => (None, &rich.stops[..]),
        };
        two.into_iter().flatten().chain(many.iter().copied())
    }

    /// Returns how far along it the points of a box of this size are.
    pub fn along(&self, size: [f32; 2]) -> Along {
        self.line().along(size)
    }

    /// Returns whether nothing shows through it.
    pub fn is_opaque(&self) -> bool {
        self.stops().all(|(_, color)| color.0[3] == u8::MAX)
    }

    /// Returns the color of it that hides the most of what is under it.
    pub fn strongest(&self) -> Rgba {
        let colors = self.stops().map(|(_, color)| color);
        let stronger = |one: Rgba, other: Rgba| if other.0[3] > one.0[3] { other } else { one };
        colors.reduce(stronger).unwrap_or(Rgba::TRANSPARENT)
    }

    /// Returns the style of a quad that shows it, which has room for two colors through the whole
    /// box. For any other, `is_ramp` is true, and this only stands for the one that a scene gives.
    pub fn style(&self) -> QuadStyle {
        match &self.0 {
            Kind::Simple {
                ends: [from, to],
                radians,
            } => QuadStyle::gradient(*from, *to, *radians),
            Kind::Rich(_) if self.strongest().0[3] == 0 => QuadStyle::fill(Rgba::TRANSPARENT),
            Kind::Rich(_) => QuadStyle::ramp(u16::MAX, 0, self),
        }
    }

    pub(crate) fn closest_in_two_colors(&self) -> QuadStyle {
        let mut colors = self.stops().map(|(_, color)| color);
        let first = colors.next().unwrap_or_default();
        QuadStyle::gradient(first, colors.last().unwrap_or(first), PI)
    }

    pub(crate) fn line(&self) -> Line {
        match &self.0 {
            Kind::Simple { radians, .. } => Way::Angle(*radians).into(),
            Kind::Rich(rich) => rich.way.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_4;

    use super::*;
    use crate::Radii;

    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const GREEN: Rgba = Rgba::rgb(0, 255, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);

    fn places(gradient: &Gradient) -> Vec<f32> {
        gradient.stops().map(|(place, _)| place).collect()
    }

    #[test]
    fn colors_with_no_place_are_evenly_between_the_others() {
        let even = Gradient::new([RED, GREEN, BLUE, RED, GREEN]);
        assert_eq!(places(&even), [0.0, 0.25, 0.5, 0.75, 1.0]);
        let colors: Vec<Rgba> = even.stops().map(|(_, color)| color).collect();
        assert_eq!(colors, [RED, GREEN, BLUE, RED, GREEN]);

        let at = |place: f32| ColorStop::from((place, RED));
        let free = ColorStop::from(BLUE);
        let mixed = Gradient::new([free, at(0.4), free, free, at(0.7), free]);
        let expected = [0.0, 0.4, 0.5, 0.6, 0.7, 1.0];
        for (place, expected) in places(&mixed).into_iter().zip(expected) {
            assert!((place - expected).abs() < 1e-6, "{place} for {expected}");
        }
    }

    #[test]
    fn a_gradient_in_a_mirror_has_each_color_on_the_other_side() {
        let simple = Gradient::new([RED, BLUE]);
        let rich = Gradient::new([RED, GREEN, BLUE]);
        let corner = ([0.1, 0.0], [0.7, 0.9]);
        for gradient in [
            simple.clone().angle(1.1),
            rich.clone().angle(FRAC_PI_4),
            rich.clone().between(corner.0, corner.1),
            rich.stretched_between(corner.0, corner.1),
        ] {
            let (here, there) = (gradient.along([80.0, 30.0]), gradient.mirrored());
            let there = there.along([80.0, 30.0]);
            for [x, y] in [[0.0, 0.0], [0.3, 0.9], [1.0, 0.5]] {
                let off = here.at([x, y]) - there.at([1.0 - x, y]);
                assert!(off.abs() < 1e-4, "{gradient:?} at {x}, {y}: {off}");
            }
        }
        let style = simple
            .angle(1.1)
            .style()
            .with_radii(Radii::each([9.0, 0.0, 0.0, 0.0]));
        let mirrored = style.mirrored();
        assert_eq!(mirrored.radii(), Radii::each([0.0, 9.0, 0.0, 0.0]));
        assert_ne!(mirrored.kind(), style.kind());
        assert_eq!(mirrored.mirrored(), style);
    }

    #[test]
    fn a_color_is_never_before_the_one_that_it_follows() {
        let stops = [(0.5, RED), (0.2, GREEN), (7.0, BLUE), (0.0, RED)];
        assert_eq!(places(&Gradient::new(stops)), [0.5, 0.5, 1.0, 1.0]);
        let odd = [(f32::NAN, RED), (-3.0, GREEN), (0.5, BLUE)];
        assert_eq!(places(&Gradient::new(odd)), [0.0, 0.0, 0.5]);
        assert_eq!(places(&Gradient::new([(0.3, RED)])), [0.3]);
        assert_eq!(places(&Gradient::new([RED])), [0.0]);
        assert_eq!(places(&Gradient::new([RED; 0])), []);
    }

    #[test]
    fn a_gradient_takes_no_more_than_a_style() {
        assert_eq!(size_of::<Gradient>(), size_of::<QuadStyle>());
    }

    #[test]
    fn two_colors_through_a_whole_box_fit_in_a_style() {
        let down = Gradient::new([RED, BLUE]);
        assert_eq!(down.style(), QuadStyle::gradient(RED, BLUE, PI));
        assert_eq!(Gradient::new([(0.0, RED), (1.0, BLUE)]), down);
        let turned = down.clone().angle(1.0).style();
        assert_eq!(turned, QuadStyle::gradient(RED, BLUE, 1.0));
        let others = [
            down.between([0.0; 2], [1.0; 2]),
            Gradient::new([(0.0, RED), (0.9, BLUE)]),
            Gradient::new([RED, GREEN, BLUE]),
        ];
        assert!(others.iter().all(|gradient| gradient.style().is_ramp()));

        let clear = Gradient::new([Rgba::new(9, 9, 9, 0); 3]).style();
        assert_eq!(clear, QuadStyle::fill(Rgba::TRANSPARENT));
    }

    #[test]
    fn a_line_from_one_side_to_the_one_across_it_is_an_angle() {
        let lines = [
            ([0.5, 0.0], [0.5, 1.0]),
            ([0.2, 1.0], [0.2, 0.0]),
            ([0.0, 0.5], [1.0, 0.5]),
            ([1.0, 0.0], [0.0, 0.0]),
        ];
        for stops in [vec![RED, BLUE], vec![RED, GREEN, BLUE]] {
            let colors = Gradient::new(stops);
            for (start, end) in lines {
                let straight = colors.clone().between(start, end);
                assert_eq!(straight, colors.clone().stretched_between(start, end));
                let ends = [(start, 0.0), (end, 1.0), ([0.5, 0.5], 0.5)];
                assert_along(&straight, [200.0, 50.0], &ends);
                assert_eq!(straight.style().is_ramp(), colors.style().is_ramp());
            }
        }
        let slanted = Gradient::new([RED, BLUE]).between([0.2, 0.0], [0.3, 1.0]);
        assert!(slanted.style().is_ramp());
    }

    #[test]
    fn a_gradient_tells_how_much_it_hides() {
        let glass = Rgba::new(255, 0, 0, 90);
        let fading = Gradient::new([Rgba::TRANSPARENT, glass, Rgba::TRANSPARENT]);
        assert!(!fading.is_opaque() && Gradient::new([RED, BLUE]).is_opaque());
        assert_eq!(fading.strongest(), glass);
        assert_eq!(Gradient::new([GREEN, RED]).strongest(), GREEN);
    }

    fn assert_along(gradient: &Gradient, size: [f32; 2], expected: &[([f32; 2], f32)]) {
        for (point, expected) in expected {
            let along = gradient.along(size).at(*point);
            assert!(
                (along - expected).abs() < 1e-5,
                "{along} for {expected} at {point:?}"
            );
        }
    }

    #[test]
    fn a_line_at_an_angle_goes_from_corner_to_corner() {
        let colors = Gradient::new([RED, BLUE]);
        let down = [([0.3, 0.0], 0.0), ([0.9, 1.0], 1.0), ([0.5, 0.25], 0.25)];
        assert_along(&colors, [200.0, 50.0], &down);
        let slanted = colors.angle(3.0 * FRAC_PI_4);
        let ends = [([0.0, 0.0], 0.0), ([1.0, 1.0], 1.0), ([1.0, 0.0], 0.8)];
        assert_along(&slanted, [200.0, 50.0], &ends);
    }

    #[test]
    fn a_line_between_two_points_is_crossed_at_right_angles_in_the_box_or_before_it_is_stretched() {
        let colors = Gradient::new([RED, BLUE]);
        let inside = colors.clone().between([0.25, 0.5], [0.75, 0.5]);
        let across = [([0.25, 0.0], 0.0), ([0.75, 1.0], 1.0), ([1.0, 0.5], 1.5)];
        assert_along(&inside, [200.0, 50.0], &across);

        let corners = colors.clone().between([0.0; 2], [1.0; 2]);
        let beside = 40_000.0 / (40_000.0 + 2_500.0);
        let straight = [([0.0, 0.0], 0.0), ([1.0, 1.0], 1.0), ([1.0, 0.0], beside)];
        assert_along(&corners, [200.0, 50.0], &straight);
        let stretched = colors.stretched_between([0.0; 2], [1.0; 2]);
        let even = [([0.0, 0.0], 0.0), ([1.0, 1.0], 1.0), ([1.0, 0.0], 0.5)];
        assert_along(&stretched, [200.0, 50.0], &even);
    }

    #[test]
    fn everything_is_past_a_line_with_no_length() {
        let colors = Gradient::new([RED, BLUE]);
        let point = colors.clone().between([0.5; 2], [0.5; 2]);
        assert_along(
            &point,
            [20.0, 20.0],
            &[([0.0, 0.0], 1.0), ([1.0, 1.0], 1.0)],
        );
        assert_along(&colors, [20.0, 0.0], &[([0.0, 0.0], 1.0)]);
    }
}

//! The contents of a Lottie file. What other parts refer to is in lists, and they have its index.

use std::sync::Arc;

use aratu_vector::{Affine, Cap, Join, Point};

use crate::bezier::Bezier;
use crate::props::Prop;

// An index into the names of a movie, of which the first is empty.
pub(crate) type NameId = u32;

#[derive(Debug, Default)]
pub(crate) struct Movie {
    pub(crate) bytes: usize,
    pub(crate) layers_shown: usize,
    pub(crate) size: Point,
    pub(crate) frames: [f32; 2],
    pub(crate) rate: f32,
    pub(crate) layers: Vec<Layer>,
    pub(crate) comps: Vec<Vec<Layer>>,
    pub(crate) motions: Vec<Motion>,
    pub(crate) shapes: Vec<Vec<Shape>>,
    pub(crate) masks: Vec<Vec<Mask>>,
    pub(crate) remaps: Vec<Prop<f32>>,
    pub(crate) pictures: Vec<Option<Picture>>,
    pub(crate) marks: Vec<Mark>,
    pub(crate) names: Vec<String>,
    pub(crate) not_drawn: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark {
    pub(crate) name: String,
    pub(crate) frames: [f32; 2],
}

// Each level is half as wide and high as the one before, for a picture that is shown smaller.
#[derive(Debug)]
pub(crate) struct Picture {
    pub(crate) size: Point,
    pub(crate) levels: Vec<Level>,
}

#[derive(Debug)]
pub(crate) struct Level {
    pub(crate) size: [u32; 2],
    pub(crate) texels: Arc<Vec<u8>>,
}

#[derive(Debug)]
pub(crate) struct Layer {
    pub(crate) name: NameId,
    pub(crate) parent: Option<usize>,
    pub(crate) motion: usize,
    pub(crate) frames: [f32; 2],
    pub(crate) is_hidden: bool,
    pub(crate) is_only_a_matte: bool,
    pub(crate) masks: Option<usize>,
    pub(crate) matte: Option<Matte>,
    pub(crate) content: Content,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Content {
    Nothing,
    Shapes(usize),
    Picture(usize),
    Layers(Nested),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Nested {
    pub(crate) comp: usize,
    pub(crate) size: Point,
    pub(crate) start: f32,
    pub(crate) stretch: f32,
    pub(crate) remap: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Matte {
    pub(crate) layer: usize,
    pub(crate) is_by_light: bool,
    pub(crate) is_inverted: bool,
}

#[derive(Debug)]
pub(crate) struct Mask {
    pub(crate) mode: MaskMode,
    pub(crate) is_inverted: bool,
    pub(crate) outline: Prop<Bezier>,
    pub(crate) opacity: Prop<f32>,
    pub(crate) growth: Prop<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MaskMode {
    Add,
    Subtract,
    Intersect,
    Difference,
}

#[derive(Clone, Debug)]
pub(crate) struct Motion {
    pub(crate) anchor: Prop<Point>,
    pub(crate) position: Position,
    pub(crate) scale: Prop<Point>,
    pub(crate) rotation: Prop<f32>,
    pub(crate) skew: Prop<f32>,
    pub(crate) skew_axis: Prop<f32>,
    pub(crate) opacity: Prop<f32>,
    pub(crate) follows_path: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum Position {
    Together(Prop<Point>),
    Apart(Box<[Prop<f32>; 2]>),
}

#[derive(Debug)]
pub(crate) enum Shape {
    Group(Group),
    Path(Prop<Bezier>),
    Ellipse(Box<Ellipse>),
    Rectangle(Box<Rectangle>),
    Star(Box<Star>),
    Style(Box<Style>),
    Trim(Box<Trim>),
    Round(Prop<f32>),
    Repeat(Box<Repeater>),
    Merge(Merge),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Group {
    pub(crate) name: NameId,
    pub(crate) motion: usize,
    pub(crate) shapes: usize,
}

#[derive(Debug)]
pub(crate) struct Ellipse {
    pub(crate) center: Prop<Point>,
    pub(crate) size: Prop<Point>,
    pub(crate) is_reversed: bool,
}

#[derive(Debug)]
pub(crate) struct Rectangle {
    pub(crate) center: Prop<Point>,
    pub(crate) size: Prop<Point>,
    pub(crate) radius: Prop<f32>,
    pub(crate) is_reversed: bool,
}

#[derive(Debug)]
pub(crate) struct Star {
    pub(crate) center: Prop<Point>,
    pub(crate) points: Prop<f32>,
    pub(crate) rotation: Prop<f32>,
    pub(crate) outer: [Prop<f32>; 2],
    pub(crate) inner: Option<[Prop<f32>; 2]>,
    pub(crate) is_reversed: bool,
}

// A fill, or a stroke if it has a line. It is recolored by its name, or by that of its color slot.
#[derive(Debug)]
pub(crate) struct Style {
    pub(crate) names: [NameId; 2],
    pub(crate) ink: Ink,
    pub(crate) opacity: Prop<f32>,
    pub(crate) line: Option<Line>,
    pub(crate) is_even_odd: bool,
}

#[derive(Debug)]
pub(crate) enum Ink {
    Color(Prop<[f32; 3]>),
    Gradient(Box<Gradient>),
}

// The stops are four numbers for each color, followed by two for each opacity.
#[derive(Debug)]
pub(crate) struct Gradient {
    pub(crate) stops: Prop<Vec<f32>>,
    pub(crate) colors: usize,
    pub(crate) ends: [Prop<Point>; 2],
    pub(crate) is_radial: bool,
    pub(crate) highlight: [Prop<f32>; 2],
}

#[derive(Debug)]
pub(crate) struct Line {
    pub(crate) width: Prop<f32>,
    pub(crate) cap: Cap,
    pub(crate) join: Join,
    pub(crate) miter: Prop<f32>,
    pub(crate) dashes: Vec<Prop<f32>>,
    pub(crate) dash_offset: Prop<f32>,
}

#[derive(Debug)]
pub(crate) struct Trim {
    pub(crate) ends: [Prop<f32>; 2],
    pub(crate) offset: Prop<f32>,
    pub(crate) is_over_all: bool,
}

#[derive(Debug)]
pub(crate) struct Repeater {
    pub(crate) copies: Prop<f32>,
    pub(crate) offset: Prop<f32>,
    pub(crate) is_upward: bool,
    pub(crate) motion: Motion,
    pub(crate) opacities: [Prop<f32>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Merge {
    Together,
    Subtract,
    Intersect,
    Exclude,
}

impl Movie {
    pub(crate) fn name(&self, name: NameId) -> &str {
        self.names.get(name as usize).map_or("", String::as_str)
    }

    pub(crate) fn id_of(&self, name: &str) -> Option<NameId> {
        let named = self.names.iter().skip(1).position(|own| own == name)?;
        Some(named as NameId + 1)
    }
}

impl Position {
    fn at(&self, time: f32) -> Point {
        match self {
            Self::Together(place) => place.value(time),
            Self::Apart(places) => [0, 1].map(|axis| places[axis].value(time)),
        }
    }

    fn is_still(&self, range: [f32; 2]) -> bool {
        match self {
            Self::Together(place) => place.is_still(range),
            Self::Apart(places) => places.iter().all(|place| place.is_still(range)),
        }
    }

    fn heading(&self, time: f32) -> Option<f32> {
        match self {
            Self::Together(place) => place.heading(time),
            Self::Apart(_) => None,
        }
    }
}

fn turn(degrees: f32) -> Affine {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Affine([cos, sin, -sin, cos, 0.0, 0.0])
}

fn leaning(degrees: f32, axis: f32) -> Affine {
    let lean = Affine([1.0, 0.0, (-degrees).to_radians().tan(), 1.0, 0.0, 0.0]);
    turn(-axis).after(&lean).after(&turn(axis))
}

impl Motion {
    pub(crate) fn at_rest() -> Self {
        Self {
            anchor: Prop::Still([0.0; 2]),
            position: Position::Together(Prop::Still([0.0; 2])),
            scale: Prop::Still([1.0; 2]),
            rotation: Prop::Still(0.0),
            skew: Prop::Still(0.0),
            skew_axis: Prop::Still(0.0),
            opacity: Prop::Still(1.0),
            follows_path: false,
        }
    }

    pub(crate) fn map(&self, time: f32) -> Affine {
        let [x, y] = self.anchor.value(time);
        let [across, down] = self.scale.value(time);
        let mut degrees = self.rotation.value(time);
        if self.follows_path {
            let heading = self.position.heading(time);
            degrees += heading.map_or(0.0, f32::to_degrees);
        }
        let mut map = Affine([across, 0.0, 0.0, down, -x * across, -y * down]);
        let skew = self.skew.value(time);
        if skew != 0.0 {
            map = leaning(skew, self.skew_axis.value(time)).after(&map);
        }
        if degrees != 0.0 {
            map = turn(degrees).after(&map);
        }
        Affine::translate(self.position.at(time)).after(&map)
    }

    pub(crate) fn is_still(&self, range: [f32; 2]) -> bool {
        self.anchor.is_still(range)
            && self.position.is_still(range)
            && self.scale.is_still(range)
            && self.rotation.is_still(range)
            && self.skew.is_still(range)
            && self.skew_axis.is_still(range)
    }

    pub(crate) fn repeated(&self, time: f32, times: f32) -> Affine {
        let [x, y] = self.anchor.value(time);
        let is_odd = times.round() as i32 % 2 != 0;
        let scale = self.scale.value(time).map(|by| {
            let size = by.abs().powf(times);
            if by < 0.0 && is_odd { -size } else { size }
        });
        let place = self.position.at(time);
        let turned = turn(self.rotation.value(time) * times);
        let around = turned.after(&Affine::translate([-x, -y]));
        let scaled = Affine([scale[0], 0.0, 0.0, scale[1], 0.0, 0.0]).after(&around);
        Affine::translate([place[0] * times + x, place[1] * times + y]).after(&scaled)
    }
}

fn are_still(props: &[&Prop<f32>], range: [f32; 2]) -> bool {
    props.iter().all(|prop| prop.is_still(range))
}

impl Shape {
    pub(crate) fn is_still(&self, range: [f32; 2]) -> bool {
        match self {
            Self::Group(_) | Self::Merge(_) => true,
            Self::Path(outline) => outline.is_still(range),
            Self::Ellipse(ellipse) => {
                ellipse.center.is_still(range) && ellipse.size.is_still(range)
            }
            Self::Rectangle(own) => {
                let is_there = own.center.is_still(range) && own.size.is_still(range);
                is_there && own.radius.is_still(range)
            }
            Self::Star(star) => {
                let radii = star.outer.iter().chain(star.inner.iter().flatten());
                let mut radii = radii.chain([&star.points, &star.rotation]);
                star.center.is_still(range) && radii.all(|prop| prop.is_still(range))
            }
            Self::Style(style) => style.is_still(range),
            Self::Trim(trim) => are_still(&[&trim.ends[0], &trim.ends[1], &trim.offset], range),
            Self::Round(radius) => radius.is_still(range),
            Self::Repeat(repeater) => {
                let [from, to] = &repeater.opacities;
                repeater.motion.is_still(range)
                    && are_still(&[&repeater.copies, &repeater.offset, from, to], range)
            }
        }
    }
}

impl Style {
    fn is_still(&self, range: [f32; 2]) -> bool {
        let ink = match &self.ink {
            Ink::Color(color) => color.is_still(range),
            Ink::Gradient(gradient) => {
                let [length, angle] = &gradient.highlight;
                gradient.stops.is_still(range)
                    && gradient.ends.iter().all(|end| end.is_still(range))
                    && are_still(&[length, angle], range)
            }
        };
        ink && self.opacity.is_still(range)
            && self.line.as_ref().is_none_or(|line| {
                are_still(&[&line.width, &line.miter, &line.dash_offset], range)
                    && line.dashes.iter().all(|dash| dash.is_still(range))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_near(one: Point, other: Point) -> bool {
        (0..2).all(|side| (one[side] - other[side]).abs() < 1e-3)
    }

    #[test]
    fn a_motion_scales_leans_turns_and_goes_there_in_this_order() {
        let motion = Motion {
            anchor: Prop::Still([10.0, 0.0]),
            position: Position::Together(Prop::Still([50.0, 60.0])),
            scale: Prop::Still([2.0, 1.0]),
            rotation: Prop::Still(90.0),
            ..Motion::at_rest()
        };
        let map = motion.map(0.0);
        assert!(is_near(map.apply([10.0, 0.0]), [50.0, 60.0]), "the anchor");
        assert!(
            is_near(map.apply([15.0, 0.0]), [50.0, 70.0]),
            "to the right"
        );
        assert!(is_near(map.apply([10.0, 5.0]), [45.0, 60.0]), "below");

        let leaning = Motion {
            skew: Prop::Still(45.0),
            ..Motion::at_rest()
        };
        let top = leaning.map(0.0).apply([0.0, -10.0]);
        assert!(is_near(top, [10.0, -10.0]), "{top:?}");
    }

    #[test]
    fn each_copy_goes_as_far_again() {
        let step = Motion {
            anchor: Prop::Still([10.0, 0.0]),
            position: Position::Together(Prop::Still([20.0, 0.0])),
            scale: Prop::Still([-0.5, 0.5]),
            rotation: Prop::Still(90.0),
            ..Motion::at_rest()
        };
        let right_of_anchor = |times: f32| step.repeated(0.0, times).apply([14.0, 0.0]);
        assert!(is_near(right_of_anchor(0.0), [14.0, 0.0]));
        assert!(is_near(right_of_anchor(1.0), [30.0, 2.0]));
        assert!(is_near(right_of_anchor(2.0), [49.0, 0.0]));
    }
}

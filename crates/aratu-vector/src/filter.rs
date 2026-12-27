//! What is done to the pixels of a group before it is cut and faded, step by step, as the filters of
//! SVG say.

use crate::bounds::Bounds;
use crate::{Affine, Color, Point};

const REACH_IN_DEVIATIONS: f32 = 3.0;

/// Steps that make other pixels of what a group painted. Lengths are in the units of the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    /// Where it shows. What the group painted outside is not seen by any step.
    pub area: [Point; 2],
    pub steps: Vec<Step>,
    /// What takes the place of what the group painted.
    pub shown: Source,
    /// Whether colors are mixed as light is, which is how SVG does it unless it is told otherwise.
    pub mixes_light: bool,
}

/// What a step works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// What the group painted.
    Picture,
    /// What that covers, in black.
    Shape,
    /// What an earlier step made.
    Step(u8),
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Flood(Color),
    /// What red, green, blue and alpha become: how much each takes of these four, and of one.
    Matrix(Source, Box<[[f32; 5]; 4]>),
    /// What each value of red, green, blue and alpha becomes.
    Tables(Source, Box<[[u8; 256]; 4]>),
    Move(Source, Point),
    /// Has a deviation along each axis.
    Blur(Source, Point),
    /// Takes the most of what is so near, or the least if the lengths are below zero.
    Grow(Source, Point),
    Combine(Combine, [Source; 2]),
    Blend(Blend, [Source; 2]),
}

/// How much is left of a picture where another one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    None,
    All,
    /// As much as the other one covers.
    Covered,
    Uncovered,
}

/// How one picture is put over another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Combine {
    /// By what is left of it, and of the one under it.
    Shares([Share; 2]),
    /// `[k1, k2, k3, k4]` for `k1 * one * other + k2 * one + k3 * other + k4`.
    Arithmetic([f32; 4]),
}

/// How the colors of one picture are mixed with those under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    Multiply,
    Screen,
    Darken,
    Lighten,
    Overlay,
    HardLight,
    SoftLight,
    Dodge,
    Burn,
    Difference,
    Exclusion,
}

impl Combine {
    pub const OVER: Self = Self::Shares([Share::All, Share::Uncovered]);
}

impl Step {
    pub(crate) fn sources(&self) -> [Source; 2] {
        match self {
            Self::Flood(_) => [Source::Nothing; 2],
            Self::Matrix(one, _)
            | Self::Tables(one, _)
            | Self::Move(one, _)
            | Self::Blur(one, _)
            | Self::Grow(one, _) => [*one, Source::Nothing],
            Self::Combine(_, both) | Self::Blend(_, both) => *both,
        }
    }

    fn reach(&self) -> Point {
        match self {
            Self::Move(_, by) | Self::Grow(_, by) => by.map(f32::abs),
            Self::Blur(_, deviations) => deviations.map(|one| one * REACH_IN_DEVIATIONS),
            _ => [0.0; 2],
        }
    }

    // One color put over another is the same in any space of colors, but for the edges.
    fn mixes_colors(&self) -> bool {
        !matches!(
            self,
            Self::Flood(_) | Self::Move(..) | Self::Grow(..) | Self::Combine(..)
        ) || matches!(self, Self::Combine(Combine::Arithmetic(_), _))
    }
}

impl Filter {
    pub(crate) fn area_in(&self, map: &Affine) -> Option<Bounds> {
        let [[left, top], [right, bottom]] = self.area;
        let corners = [[left, top], [right, top], [left, bottom], [right, bottom]];
        crate::bounds::around(corners.map(|corner| map.apply(corner)))
    }

    /// Returns how far from what the group painted its steps can show something.
    pub fn reach(&self) -> Point {
        let mut known: Vec<Point> = Vec::with_capacity(self.steps.len());
        for step in &self.steps {
            let of = |source| match source {
                Source::Step(at) => known[usize::from(at)],
                Source::Picture | Source::Shape | Source::Nothing => [0.0; 2],
            };
            let [one, other] = step.sources().map(of);
            let own = step.reach();
            known.push([0, 1].map(|side| one[side].max(other[side]) + own[side]));
        }
        known.into_iter().fold([0.0; 2], |most, reach| {
            [0, 1].map(|side| most[side].max(reach[side]))
        })
    }

    pub(crate) fn mixes_colors_of_picture(&self) -> bool {
        let mut has_colors: Vec<bool> = Vec::with_capacity(self.steps.len());
        self.steps.iter().any(|step| {
            let is_colored = step.sources().iter().any(|source| match source {
                Source::Picture => true,
                Source::Step(at) => has_colors[usize::from(*at)],
                Source::Shape | Source::Nothing => false,
            });
            has_colors.push(is_colored);
            is_colored && step.mixes_colors()
        })
    }
}

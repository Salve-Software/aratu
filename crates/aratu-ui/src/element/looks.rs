//! What an element paints around what is in it.

use aratu_scene::{Corners, Rgba};
use aratu_shell::Insets;

use super::Element;
use super::props::{IntoProp, Prop};

/// The shape of an element's box in one color, blurred, spread and moved from under it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shadow {
    pub color: Rgba,
    pub blur: f32,
    pub offset: [f32; 2],
    pub spread: f32,
}

/// A fill from one color to another along a line at `radians` from upwards, clockwise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gradient {
    pub from: Rgba,
    pub to: Rgba,
    pub radians: f32,
}

/// What an element paints beyond a fill and a border all around, which few do.
#[derive(Default)]
pub(crate) struct TrimSpec {
    pub(crate) gradient: Option<Prop<Gradient>>,
    pub(crate) shadow: Option<Prop<Shadow>>,
    pub(crate) edges: Vec<(Insets, Prop<Rgba>)>,
}

impl Element {
    pub fn background<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.background = Some(color.into_prop().0);
        self
    }

    /// Fills the element with a gradient, in place of a background.
    pub fn gradient<Kind>(mut self, gradient: impl IntoProp<Gradient, Kind>) -> Self {
        self.trim.get_or_insert_default().gradient = Some(gradient.into_prop().0);
        self
    }

    /// Paints a shadow of the element's box under it, which taps go through.
    pub fn shadow<Kind>(mut self, shadow: impl IntoProp<Shadow, Kind>) -> Self {
        self.trim.get_or_insert_default().shadow = Some(shadow.into_prop().0);
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.round.0 = radius;
        self
    }

    /// Rounds only `corners` by the radius, and leaves the others square.
    pub fn corners(mut self, corners: Corners) -> Self {
        self.round.1 = corners;
        self
    }

    pub fn border<Kind>(mut self, width: f32, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.border = (width, color.into_prop().0);
        self
    }

    /// Paints a line inside each side as wide as `widths` say, besides the ones it already has.
    pub fn border_edges<Kind>(mut self, widths: Insets, color: impl IntoProp<Rgba, Kind>) -> Self {
        let edges = &mut self.trim.get_or_insert_default().edges;
        edges.push((widths, color.into_prop().0));
        self
    }
}

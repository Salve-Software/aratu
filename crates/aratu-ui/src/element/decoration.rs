//! Backgrounds, borders and shadows.

use aratu_scene::{Corners, Gradient, Rgba};
use aratu_shell::Insets;
use smallvec::SmallVec;

use super::Element;
use super::props::{IntoProp, Prop, copied};

/// A box shadow, with the meaning its parts have in CSS.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shadow {
    pub color: Rgba,
    pub blur: f32,
    pub offset: [f32; 2],
    pub spread: f32,
}

#[derive(Default)]
pub(crate) struct DecorationSpec {
    pub(crate) gradient: Option<Prop<Gradient>>,
    pub(crate) shadows: SmallVec<[Prop<Shadow>; 1]>,
    pub(crate) inner_shadows: Vec<Prop<Shadow>>,
    pub(crate) edges: Vec<(Insets, Prop<Rgba>)>,
}

impl DecorationSpec {
    pub(crate) fn copied(&self) -> Result<Self, &'static str> {
        let edges = self.edges.iter();
        let edges = edges.map(|(widths, color)| Ok((*widths, color.copied()?)));
        let all = |shadows: &[Prop<Shadow>]| {
            let copies = shadows.iter().map(Prop::copied);
            copies.collect::<Result<SmallVec<_>, _>>()
        };
        Ok(Self {
            gradient: copied(self.gradient.as_ref())?,
            shadows: all(&self.shadows)?,
            inner_shadows: all(&self.inner_shadows)?.into_vec(),
            edges: edges.collect::<Result<_, _>>()?,
        })
    }
}

impl Element {
    pub fn background<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.background = Some(color.into_prop().0);
        self
    }

    /// Sets a gradient, which replaces the background.
    pub fn gradient<Kind>(mut self, gradient: impl IntoProp<Gradient, Kind>) -> Self {
        self.decoration.get_or_insert_default().gradient = Some(gradient.into_prop().0);
        self
    }

    /// Adds a shadow under the element, and under those that it has. It does not receive taps.
    pub fn shadow<Kind>(mut self, shadow: impl IntoProp<Shadow, Kind>) -> Self {
        let shadows = &mut self.decoration.get_or_insert_default().shadows;
        shadows.push(shadow.into_prop().0);
        self
    }

    /// Adds a shadow inside of the border, over the background and under what is in the element,
    /// as an `inset` one of CSS.
    pub fn inner_shadow<Kind>(mut self, shadow: impl IntoProp<Shadow, Kind>) -> Self {
        let shadows = &mut self.decoration.get_or_insert_default().inner_shadows;
        shadows.push(shadow.into_prop().0);
        self
    }

    /// Shows the element only where `mask` is opaque, whatever its color, and as much as it is. It is
    /// laid out in a column as large as the element, and takes no touches.
    #[track_caller]
    pub fn mask(mut self, mask: impl Into<Self>) -> Self {
        self.push_mask(mask.into());
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radii = self.radii.radius(radius);
        self
    }

    /// Sets which corners `radius` rounds.
    pub fn corners(mut self, corners: Corners) -> Self {
        self.radii = self.radii.only(corners);
        self
    }

    /// Gives some corners another radius than the one `radius` gave to all of them before.
    pub fn corner_radius(mut self, corners: Corners, radius: f32) -> Self {
        self.radii = self.radii.with(corners, radius);
        self
    }

    pub fn border<Kind>(mut self, width: f32, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.border = (width, color.into_prop().0);
        self
    }

    /// Adds a border with its own width on each side.
    pub fn border_edges<Kind>(mut self, widths: Insets, color: impl IntoProp<Rgba, Kind>) -> Self {
        let edges = &mut self.decoration.get_or_insert_default().edges;
        edges.push((widths, color.into_prop().0));
        self
    }
}

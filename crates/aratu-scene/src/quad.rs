use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};

use crate::radii::Rounding;
use crate::{Corners, Gradient, Radii, Rect, Rgba};

const SUBUNITS: f32 = 64.0;
const ANGLE_STEPS: f32 = 65_536.0;

const BOX: u16 = 0;
const GRADIENT: u16 = 1;
const SHADOW: u16 = 2;
const RAMP: u16 = 3;

const fn parts(points: f32) -> u16 {
    (points * SUBUNITS + 0.5) as u16
}

fn points(parts: u16) -> f32 {
    f32::from(parts) / SUBUNITS
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QuadKind {
    Box,
    Gradient {
        radians: f32,
    },
    Shadow {
        blur: f32,
    },
    /// A gradient that is not in the style, but among the `Ramps` of the scene.
    Ramp {
        number: u16,
    },
}

/// How a quad is painted: a fill with a border, a gradient or a shadow, with rounded corners.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct QuadStyle {
    pub fill: Rgba,
    pub border_color: Rgba,
    rounding: Rounding,
}

impl QuadStyle {
    // The extent is the width of a border, the turn of a gradient, the blur of a shadow or the
    // number of a ramp.
    const fn new(kind: u16, extent: u16, fill: Rgba, border_color: Rgba) -> Self {
        Self {
            fill,
            border_color,
            rounding: Rounding::new(kind, extent),
        }
    }

    pub const fn fill(fill: Rgba) -> Self {
        Self::new(BOX, 0, fill, Rgba::TRANSPARENT)
    }

    /// Creates a gradient along a line at `radians` clockwise from the top.
    pub fn gradient(from: Rgba, to: Rgba, radians: f32) -> Self {
        let turns = (radians / TAU).rem_euclid(1.0);
        let extent = (turns * ANGLE_STEPS).round() as u32 as u16;
        Self::new(GRADIENT, extent, from, to)
    }

    // The second color of a ramp is opaque if all of them are. The rest of it is a version, for the
    // style to be another when the number is of another gradient.
    pub(crate) fn ramp(number: u16, version: u32, gradient: &Gradient) -> Self {
        let [low, middle, high, _] = version.to_le_bytes();
        let alpha = if gradient.is_opaque() { u8::MAX } else { 0 };
        let version = Rgba::new(low, middle, high, alpha);
        Self::new(RAMP, number, gradient.strongest(), version)
    }

    /// Creates a shadow, blurred by `blur` points on each side of the edge.
    pub const fn shadow(color: Rgba, blur: f32) -> Self {
        Self::new(SHADOW, parts(blur), color, Rgba::TRANSPARENT)
    }

    pub const fn with_radii(self, radii: Radii) -> Self {
        Self {
            rounding: self.rounding.with_radii(radii),
            ..self
        }
    }

    pub const fn radius(self, radius: f32) -> Self {
        self.with_radii(self.radii().radius(radius))
    }

    /// Rounds only these corners.
    pub const fn corners(self, corners: Corners) -> Self {
        self.with_radii(self.radii().only(corners))
    }

    pub const fn radii(&self) -> Radii {
        self.rounding.radii()
    }

    /// Sets a border inside the edge; gradients and shadows have none.
    pub const fn border(self, width: f32, color: Rgba) -> Self {
        assert!(self.rounding.flags() == BOX, "only a box has a border");
        let extent = parts(width);
        let border_color = if extent > 0 { color } else { Rgba::TRANSPARENT };
        Self::new(BOX, extent, self.fill, border_color).with_radii(self.radii())
    }

    pub fn kind(&self) -> QuadKind {
        let extent = self.rounding.number();
        match self.rounding.flags() {
            GRADIENT => QuadKind::Gradient {
                radians: f32::from(extent) / ANGLE_STEPS * TAU,
            },
            SHADOW => QuadKind::Shadow {
                blur: points(extent),
            },
            RAMP => QuadKind::Ramp { number: extent },
            _ => QuadKind::Box,
        }
    }

    pub fn border_width(&self) -> f32 {
        match self.rounding.flags() {
            BOX => points(self.rounding.number()),
            _ => 0.0,
        }
    }

    /// Returns how far a shadow paints past its rectangle; zero for anything else.
    pub fn shadow_margin(&self) -> f32 {
        match self.kind() {
            QuadKind::Shadow { blur } => 1.5 * blur,
            _ => 0.0,
        }
    }

    pub fn is_shadow(&self) -> bool {
        self.rounding.flags() == SHADOW
    }

    /// Returns whether it is a gradient among the `Ramps` of the scene.
    pub fn is_ramp(&self) -> bool {
        self.rounding.flags() == RAMP
    }

    fn is_fill(&self) -> bool {
        self.rounding.flags() == BOX && self.rounding.number() == 0
    }

    /// Returns whether it is a plain fill, with all its corners equal.
    pub fn is_plain(&self) -> bool {
        self.is_fill() && self.radii().alike().is_some()
    }

    /// Returns whether the arc of a corner goes past the middle of a side, in a box of this size.
    pub fn has_long_arc(&self, size: [f32; 2]) -> bool {
        let radii = self.radii();
        let shorter_side = size[0].min(size[1]);
        let may_be_long = radii.alike().is_none() && radii.largest() > shorter_side / 2.0;
        may_be_long
            && radii
                .within(size)
                .into_iter()
                .any(|it| it > shorter_side / 2.0)
    }

    /// Returns whether it hides everything under it, corners included.
    pub fn is_opaque(&self) -> bool {
        self.is_fill() && self.fill.0[3] == u8::MAX && self.radii().are_none()
    }

    /// Returns the part of `rect` that hides what is under it.
    pub fn opaque_rect(&self, rect: Rect) -> Option<Rect> {
        let [fill, end] = [self.fill, self.border_color].map(|color| color.0[3] == u8::MAX);
        let is_opaque = match self.rounding.flags() {
            SHADOW => false,
            GRADIENT | RAMP => fill && end,
            _ => fill,
        };
        let Rect { x, y, w, h } = rect;
        is_opaque.then(|| {
            let radius = self.radii().within([w, h]).into_iter().fold(0.0, f32::max);
            if h > w {
                Rect::new(x, y + radius, w, (h - 2.0 * radius).max(0.0))
            } else {
                Rect::new(x + radius, y, (w - 2.0 * radius).max(0.0), h)
            }
        })
    }

    /// Returns whether it paints nothing.
    pub fn is_transparent(&self) -> bool {
        self.fill.0[3] | self.border_color.0[3] == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);

    #[test]
    fn a_style_takes_sixteen_bytes_and_none_set_paints_nothing() {
        assert_eq!(size_of::<QuadStyle>(), 16);
        let none = QuadStyle::default();
        assert_eq!(none, QuadStyle::fill(Rgba::TRANSPARENT));
        assert_eq!(none.kind(), QuadKind::Box);
        assert_eq!(none.radii(), Radii::NONE);
    }

    #[test]
    fn lengths_are_kept_to_a_sixty_fourth_of_a_point() {
        let style = QuadStyle::fill(RED).radius(12.5).border(1.0 / 3.0, BLUE);
        assert_eq!(style.radii(), Radii::all(12.5));
        assert!((style.border_width() - 1.0 / 3.0).abs() < 0.5 / 64.0);
        let huge = QuadStyle::fill(RED).radius(1e9).border(-3.0, BLUE);
        assert!(huge.radii().largest() > 4_000.0, "as much as fits");
        assert_eq!(huge.border_width(), 0.0);
    }

    #[test]
    fn an_angle_is_kept_whichever_way_it_was_turned() {
        let angle = |radians| match QuadStyle::gradient(RED, BLUE, radians).kind() {
            QuadKind::Gradient { radians } => radians,
            other => panic!("{other:?}"),
        };
        for eighth in 0..8 {
            let radians = eighth as f32 * TAU / 8.0;
            assert!((angle(radians) - radians).abs() < 1e-3);
            assert_eq!(angle(radians - TAU), angle(radians), "a turn less");
        }
        assert_eq!(angle(TAU), 0.0);
        assert_eq!(angle(-1e-9), 0.0, "nothing past a whole turn");
    }

    #[test]
    fn a_box_rounds_the_corners_it_is_told_to() {
        let style = QuadStyle::fill(RED).radius(4.0).corners(Corners::BOTTOM);
        assert_eq!(style.radii().to_array(), [0.0, 0.0, 4.0, 4.0]);
    }

    #[test]
    fn a_plain_box_has_nothing_but_a_fill() {
        let plain = QuadStyle::fill(RED);
        assert!(plain.is_plain() && plain.radius(4.0).is_plain());
        assert!(plain.corners(Corners::TOP).is_plain(), "no corner is round");
        assert!(!plain.radius(4.0).corners(Corners::TOP).is_plain());
        assert!(!plain.border(1.0, BLUE).is_plain());
        assert!(!QuadStyle::gradient(RED, BLUE, 0.0).is_plain());
        assert!(!QuadStyle::shadow(RED, 0.0).is_plain());
    }

    #[test]
    fn a_box_is_opaque_when_nothing_shows_through_it() {
        let whole = QuadStyle::fill(RED);
        assert!(whole.is_opaque() && whole.corners(Corners::NONE).is_opaque());
        assert!(whole.radius(8.0).corners(Corners::NONE).is_opaque());
        assert!(!whole.radius(8.0).is_opaque());
        assert!(!QuadStyle::fill(Rgba::new(255, 0, 0, 254)).is_opaque());
        assert!(!QuadStyle::shadow(RED, 0.0).is_opaque());
        assert!(!QuadStyle::gradient(RED, BLUE, 0.0).is_opaque());
    }

    #[test]
    fn a_box_hides_what_is_between_its_round_corners() {
        let rect = Rect::new(10.0, 20.0, 100.0, 50.0);
        let part = |style: QuadStyle, rect| style.opaque_rect(rect);
        let whole = QuadStyle::fill(RED);
        assert_eq!(part(whole, rect), Some(rect));
        assert_eq!(part(whole.border(2.0, Rgba::TRANSPARENT), rect), Some(rect));
        let wide = Rect::new(18.0, 20.0, 84.0, 50.0);
        assert_eq!(part(whole.radius(8.0), rect), Some(wide));
        let tall = Rect::new(0.0, 8.0, 50.0, 84.0);
        let upright = Rect::new(0.0, 0.0, 50.0, 100.0);
        assert_eq!(part(whole.radius(8.0), upright), Some(tall));
        let pill = part(whole.radius(80.0), rect);
        assert_eq!(pill, Some(Rect::new(35.0, 20.0, 50.0, 50.0)));
        let radii = Radii::all(6.0).with(Corners::BOTTOM_LEFT, 12.0);
        let uneven = Rect::new(22.0, 20.0, 76.0, 50.0);
        assert_eq!(part(whole.with_radii(radii), rect), Some(uneven));
        let quarter = whole.with_radii(Radii::NONE.with(Corners::TOP_LEFT, 40.0));
        let nothing = part(quarter, Rect::new(0.0, 0.0, 50.0, 40.0));
        assert!(nothing.is_some_and(|part| part.w == 0.0), "{nothing:?}");

        let glass = Rgba::new(255, 0, 0, 254);
        assert_eq!(part(QuadStyle::fill(glass).border(1.0, BLUE), rect), None);
        assert_eq!(part(QuadStyle::shadow(RED, 0.0), rect), None);
        assert_eq!(part(QuadStyle::gradient(RED, BLUE, 0.0), rect), Some(rect));
        assert_eq!(part(QuadStyle::gradient(RED, glass, 0.0), rect), None);
    }

    #[test]
    fn a_style_is_clear_when_no_color_of_it_shows() {
        let clear = QuadStyle::fill(Rgba::TRANSPARENT);
        assert!(clear.is_transparent() && !QuadStyle::fill(RED).is_transparent());
        assert!(!clear.border(1.0, BLUE).is_transparent());
        assert_eq!(clear.border(0.0, BLUE), clear, "a border with no width");
        assert!(!QuadStyle::gradient(Rgba::TRANSPARENT, BLUE, 0.0).is_transparent());
        assert!(QuadStyle::shadow(Rgba::TRANSPARENT, 8.0).is_transparent());
    }

    #[test]
    fn only_a_box_has_a_border() {
        assert_eq!(QuadStyle::gradient(RED, BLUE, 3.0).border_width(), 0.0);
        let shadow = QuadStyle::shadow(Rgba::BLACK, 6.0).radius(12.0);
        assert_eq!(shadow.kind(), QuadKind::Shadow { blur: 6.0 });
        assert_eq!(shadow.radii(), Radii::all(12.0));
        assert_eq!(shadow.border_width(), 0.0);
    }
}

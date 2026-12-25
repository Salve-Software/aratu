use std::f32::consts::TAU;
use std::ops::{BitAnd, BitOr};

use bytemuck::{Pod, Zeroable};

use crate::{Rect, Rgba};

const SUBUNITS: f32 = 64.0;
const ANGLE_STEPS: f32 = 65_536.0;

const GRADIENT: u16 = 1;
const SHADOW: u16 = 2;

const fn parts(points: f32) -> u16 {
    (points * SUBUNITS + 0.5) as u16
}

fn points(parts: u16) -> f32 {
    f32::from(parts) / SUBUNITS
}

/// A set of corners of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Corners(u8);

impl Corners {
    pub const NONE: Self = Self(0);
    pub const TOP_LEFT: Self = Self(1);
    pub const TOP_RIGHT: Self = Self(2);
    pub const BOTTOM_LEFT: Self = Self(4);
    pub const BOTTOM_RIGHT: Self = Self(8);
    pub const TOP: Self = Self(3);
    pub const BOTTOM: Self = Self(12);
    pub const LEFT: Self = Self(5);
    pub const RIGHT: Self = Self(10);
    pub const ALL: Self = Self(15);

    /// Returns a bit per corner: top left, top right, bottom left, bottom right.
    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl Default for Corners {
    fn default() -> Self {
        Self::ALL
    }
}

impl BitAnd for Corners {
    type Output = Self;

    fn bitand(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

impl BitOr for Corners {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub(crate) struct Rounding {
    radius: u16,
    square: u16,
}

impl Rounding {
    pub(crate) const NONE: Self = Self {
        radius: 0,
        square: 0,
    };

    pub(crate) const fn radius(self, radius: f32) -> Self {
        Self {
            radius: parts(radius),
            ..self
        }
    }

    pub(crate) const fn corners(self, corners: Corners) -> Self {
        Self {
            square: self.square & !(Corners::ALL.0 as u16) | (Corners::ALL.0 & !corners.0) as u16,
            ..self
        }
    }

    pub(crate) const fn with_flag(self, flag: u16) -> Self {
        Self {
            square: self.square | flag,
            ..self
        }
    }

    pub(crate) const fn has_flag(self, flag: u16) -> bool {
        self.square & flag != 0
    }

    pub(crate) fn corner_radius(self) -> f32 {
        points(self.radius)
    }

    pub(crate) fn rounded(self) -> Corners {
        Corners(Corners::ALL.0 & !(self.square as u8))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QuadKind {
    Box,
    Gradient { radians: f32 },
    Shadow { blur: f32 },
}

/// How a quad is painted: a fill with a border, a gradient or a shadow, with rounded corners.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct QuadStyle {
    pub fill: Rgba,
    pub border_color: Rgba,
    rounding: Rounding,
    kind: u16,
    extent: u16,
}

impl QuadStyle {
    pub const fn fill(fill: Rgba) -> Self {
        Self {
            fill,
            border_color: Rgba::TRANSPARENT,
            rounding: Rounding::NONE,
            kind: 0,
            extent: 0,
        }
    }

    /// Creates a gradient along a line at `radians` clockwise from the top.
    pub fn gradient(from: Rgba, to: Rgba, radians: f32) -> Self {
        let turns = (radians / TAU).rem_euclid(1.0);
        Self {
            border_color: to,
            kind: GRADIENT,
            extent: (turns * ANGLE_STEPS).round() as u32 as u16,
            ..Self::fill(from)
        }
    }

    /// Creates a shadow, blurred by `blur` points on each side of the edge.
    pub const fn shadow(color: Rgba, blur: f32) -> Self {
        Self {
            kind: SHADOW,
            extent: parts(blur),
            ..Self::fill(color)
        }
    }

    pub const fn radius(self, radius: f32) -> Self {
        Self {
            rounding: self.rounding.radius(radius),
            ..self
        }
    }

    /// Rounds only these corners.
    pub const fn corners(self, corners: Corners) -> Self {
        Self {
            rounding: self.rounding.corners(corners),
            ..self
        }
    }

    /// Sets a border inside the edge; gradients and shadows have none.
    pub const fn border(self, width: f32, color: Rgba) -> Self {
        assert!(self.kind == 0, "only a box has a border");
        let extent = parts(width);
        let border_color = if extent > 0 { color } else { Rgba::TRANSPARENT };
        Self {
            border_color,
            extent,
            ..self
        }
    }

    pub fn kind(&self) -> QuadKind {
        match self.kind {
            GRADIENT => QuadKind::Gradient {
                radians: f32::from(self.extent) / ANGLE_STEPS * TAU,
            },
            SHADOW => QuadKind::Shadow {
                blur: points(self.extent),
            },
            _ => QuadKind::Box,
        }
    }

    pub fn corner_radius(&self) -> f32 {
        self.rounding.corner_radius()
    }

    pub fn rounded(&self) -> Corners {
        self.rounding.rounded()
    }

    pub fn border_width(&self) -> f32 {
        match self.kind {
            0 => points(self.extent),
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
        self.kind == SHADOW
    }

    /// Returns whether it is a plain fill, with all its corners equal.
    pub fn is_plain(&self) -> bool {
        let alike = self.rounding.radius == 0 || self.rounding.square == 0;
        self.kind == 0 && self.extent == 0 && alike
    }

    /// Returns whether it hides everything under it, corners included.
    pub fn is_opaque(&self) -> bool {
        let square = self.rounding.radius == 0 || self.rounding.square == Corners::ALL.0 as u16;
        self.kind == 0 && self.extent == 0 && square && self.fill.0[3] == u8::MAX
    }

    /// Returns the part of `rect` that hides what is under it.
    pub fn opaque_rect(&self, rect: Rect) -> Option<Rect> {
        let [fill, end] = [self.fill, self.border_color].map(|color| color.0[3] == u8::MAX);
        let is_opaque = match self.kind {
            SHADOW => false,
            GRADIENT => fill && end,
            _ => fill,
        };
        let Rect { x, y, w, h } = rect;
        let radius = self.corner_radius().min(w.min(h) / 2.0);
        is_opaque.then(|| {
            if h > w {
                Rect::new(x, y + radius, w, h - 2.0 * radius)
            } else {
                Rect::new(x + radius, y, w - 2.0 * radius, h)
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
        assert_eq!(none.rounded(), Corners::ALL);
    }

    #[test]
    fn lengths_are_kept_to_a_sixty_fourth_of_a_point() {
        let style = QuadStyle::fill(RED).radius(12.5).border(1.0 / 3.0, BLUE);
        assert_eq!(style.corner_radius(), 12.5);
        assert!((style.border_width() - 1.0 / 3.0).abs() < 0.5 / 64.0);
        let huge = QuadStyle::fill(RED).radius(1e9).border(-3.0, BLUE);
        assert!(huge.corner_radius() > 1_023.0, "as much as fits");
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
    fn corners_add_up() {
        assert_eq!(Corners::TOP_LEFT | Corners::TOP_RIGHT, Corners::TOP);
        assert_eq!(Corners::LEFT | Corners::RIGHT, Corners::ALL);
        assert!(Corners::LEFT.contains(Corners::BOTTOM_LEFT));
        assert!(!Corners::LEFT.contains(Corners::BOTTOM));
        let style = QuadStyle::fill(RED).radius(4.0).corners(Corners::BOTTOM);
        assert_eq!(style.rounded(), Corners::BOTTOM);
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
        assert_eq!((shadow.corner_radius(), shadow.border_width()), (12.0, 0.0));
    }
}

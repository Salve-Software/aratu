//! Whole pixels. Everything a layout works out is a number of them, so that a box is as large and
//! what is in it at the same distances wherever the box is.

use std::ops::Deref;

use crate::style::{Axis, Side, or_if_nan};
use crate::styles::{Common, Rare, Styles};

const ERROR_OF_A_SUM: f32 = 1.0 / 256.0;

const HALF_UP: f32 = 0.5 + ERROR_OF_A_SUM;

// Texts give their height as so many lines, a product that may be a little over a whole number.
const LESS_ROUNDING_ERROR: f32 = 1.0 - 1.0 / 1_048_576.0;

/// Rounds a height in points up to whole pixels, as a layout does with those that texts measure.
pub fn round_height_up(points: f32, scale: f32) -> f32 {
    let grid = Grid::new(scale);
    grid.points(grid.pixels_that_fit_height(points))
}

/// Rounds a width in points up to whole pixels, as a layout does with those that texts measure.
pub fn round_width_up(points: f32, scale: f32) -> f32 {
    let grid = Grid::new(scale);
    grid.points(grid.pixels_that_fit_width(points))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grid {
    scale: f32,
}

impl Default for Grid {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl Grid {
    pub(crate) fn new(scale: f32) -> Self {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        Self { scale }
    }

    pub(crate) fn pixels(self, points: f32) -> f32 {
        let pixels = (points * self.scale).round();
        if pixels == 0.0 && points != 0.0 {
            1.0_f32.copysign(points)
        } else {
            pixels
        }
    }

    pub(crate) fn points(self, pixels: f32) -> f32 {
        pixels / self.scale
    }

    pub(crate) fn scale(self) -> f32 {
        self.scale
    }

    pub(crate) fn round_half_up(self, points: f32) -> f32 {
        (points * self.scale + HALF_UP).floor()
    }

    pub(crate) fn round_up(self, points: f32) -> f32 {
        (points * self.scale - ERROR_OF_A_SUM).ceil()
    }

    pub(crate) fn snap(self, points: f32) -> f32 {
        let pixels = points * self.scale;
        let whole = pixels.round();
        if (pixels - whole).abs() < ERROR_OF_A_SUM {
            whole
        } else {
            pixels
        }
    }

    pub(crate) fn pixels_that_fit_width(self, points: f32) -> f32 {
        let pixels = (points * self.scale).ceil();
        if self.points(pixels) < points {
            pixels + 1.0
        } else {
            pixels
        }
    }

    pub(crate) fn pixels_that_fit_height(self, points: f32) -> f32 {
        (points * self.scale * LESS_ROUNDING_ERROR).ceil()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PixelStyle<'a> {
    common: &'a Common,
    styles: &'a Styles,
}

impl Deref for PixelStyle<'_> {
    type Target = Common;

    fn deref(&self) -> &Common {
        self.common
    }
}

impl<'a> PixelStyle<'a> {
    pub(crate) fn new(common: &'a Common, styles: &'a Styles) -> Self {
        Self { common, styles }
    }

    fn grid(self) -> Grid {
        self.styles.grid
    }

    fn rare(self) -> Option<&'a Rare> {
        self.styles.rare_of(self.common)
    }

    fn resolve(self, value: f32, is_fraction: bool, whole: f32) -> f32 {
        if is_fraction {
            (value * whole).round()
        } else {
            self.grid().pixels(value)
        }
    }

    fn pair(self, [across, down]: [f32; 2], fractions: u16, whole: [f32; 2]) -> [f32; 2] {
        [
            self.resolve(across, fractions & 1 != 0, whole[0]),
            self.resolve(down, fractions & 2 != 0, whole[1]),
        ]
    }

    pub(crate) fn size(self, whole: [f32; 2]) -> [f32; 2] {
        self.pair(self.common.size, self.common.size_fractions.into(), whole)
    }

    fn rare_pair(self, across: Side, down: Side, whole: [f32; 2]) -> [f32; 2] {
        let rare = self.rare().filter(|rare| rare.says_any(across, down));
        let Some(rare) = rare else {
            return [f32::NAN, f32::NAN];
        };
        let at = across as usize - Side::MinWidth as usize;
        let pair = [rare.lengths[at], rare.lengths[at + 1]];
        self.pair(pair, rare.fractions >> at, whole)
    }

    pub(crate) fn least(self, whole: [f32; 2]) -> [f32; 2] {
        self.rare_pair(Side::MinWidth, Side::MinHeight, whole)
    }

    pub(crate) fn most(self, whole: [f32; 2]) -> [f32; 2] {
        self.rare_pair(Side::MaxWidth, Side::MaxHeight, whole)
    }

    pub(crate) fn insets_before(self, whole: [f32; 2]) -> [f32; 2] {
        self.rare_pair(Side::Left, Side::Top, whole)
    }

    pub(crate) fn insets_after(self, whole: [f32; 2]) -> [f32; 2] {
        self.rare_pair(Side::Right, Side::Bottom, whole)
    }

    pub(crate) fn basis(self, whole: f32) -> f32 {
        let Some(rare) = self.rare() else {
            return f32::NAN;
        };
        let at = Side::Basis as usize - Side::MinWidth as usize;
        self.resolve(rare.lengths[at], rare.fractions & 1 << at != 0, whole)
    }

    // Left, top, right and bottom; an automatic one is nothing until the room is shared.
    pub(crate) fn margins(self, width: f32) -> [f32; 4] {
        match self.rare() {
            Some(rare) if self.common.margins.are_said() => self.resolve_margins(rare, width),
            _ => [0.0; 4],
        }
    }

    #[inline(never)]
    fn resolve_margins(self, rare: &Rare, width: f32) -> [f32; 4] {
        let first = Side::MarginLeft as usize - Side::MinWidth as usize;
        [0, 1, 2, 3].map(|side| {
            let is_fraction = rare.fractions & 1 << (first + side) != 0;
            let margin = self.resolve(rare.lengths[first + side], is_fraction, width);
            or_if_nan(margin, 0.0)
        })
    }

    pub(crate) fn margins_in(self, around: PixelStyle<'_>, width: f32) -> [f32; 4] {
        let mut margins = self.margins(width);
        if self.common.margins.cover_sides() && around.may_be_covered() {
            let [left, _, right, _] = around.pads();
            margins[0] -= left;
            margins[2] -= right;
        }
        margins
    }

    pub(crate) fn may_be_covered(self) -> bool {
        let Common {
            direction,
            wraps,
            reversed,
            stacking,
            ..
        } = self.common;
        *direction == Axis::Vertical && !wraps && !reversed && !stacking.keeps_padding()
    }

    pub(crate) fn has_spaces(self) -> bool {
        self.common.padding.get() != [0.0; 4] || self.common.gaps.get() != [0.0; 2]
    }

    pub(crate) fn margin_size(self, width: f32) -> [f32; 2] {
        let [left, top, right, bottom] = self.margins(width);
        [left + right, top + bottom]
    }

    pub(crate) fn has_basis(self) -> bool {
        let at = Side::Basis as usize - Side::MinWidth as usize;
        self.rare().is_some_and(|rare| !rare.lengths[at].is_nan())
    }

    // A child that does not say how much it gives way keeps a size that is in points.
    pub(crate) fn shrink_of(self, child: PixelStyle<'_>) -> f32 {
        if let Some(factor) = child.common.shrink.factor() {
            return factor;
        }
        let axis = self.common.direction;
        let is_fraction = child.common.size_fractions & 1 << axis as usize != 0;
        let is_in_points = child.common.is_sized(axis as usize) && !is_fraction;
        let is_held = is_in_points || child.ratio() > 0.0 || self.common.scrolls.goes_along(axis);
        if is_held { 0.0 } else { 1.0 }
    }

    pub(crate) fn goes_by_height_of(self, column: PixelStyle<'_>) -> bool {
        let own = self.common;
        if own.hidden {
            return false;
        }
        let shares_room = !own.absolute
            && (own.grow != 0.0
                || column.shrink_of(self) != 0.0
                || own.margins.count_auto(Axis::Vertical as usize) != 0);
        let is_held_by_the_bottom = |rare: &Rare| {
            let bottom = rare.lengths[Side::Bottom as usize - Side::MinWidth as usize];
            own.absolute && !bottom.is_nan()
        };
        let rare = self.rare();
        let is_part = rare.is_some_and(Rare::has_parts_of_height) || own.has_height_fraction();
        shares_room || is_part || rare.is_some_and(is_held_by_the_bottom)
    }

    pub(crate) fn may_follow_height_around(self) -> bool {
        let is_part = |rare: &Rare| rare.fractions != 0 || rare.ratio > 0.0;
        self.common.has_height_fraction() || self.rare().is_some_and(is_part)
    }

    pub(crate) fn ratio(self) -> f32 {
        self.rare().map_or(0.0, |rare| rare.ratio)
    }

    pub(crate) fn is_max_content(self) -> bool {
        self.rare().is_some_and(|rare| rare.max_content)
    }

    pub(crate) fn pads(self) -> [f32; 4] {
        let padding = || self.common.padding.get();
        if padding().map(f32::to_bits) == [0; 4] {
            return [0.0; 4];
        }
        padding().map(|side| self.grid().pixels(side))
    }

    pub(crate) fn pad_before(self, axis: usize) -> f32 {
        self.grid().pixels(self.common.padding.get()[axis])
    }

    pub(crate) fn padding_size(self) -> [f32; 2] {
        let [left, top, right, bottom] = self.pads();
        [left + right, top + bottom]
    }

    pub(crate) fn inside_of(self, [width, height]: [f32; 2]) -> [f32; 2] {
        let [across, down] = self.padding_size();
        [(width - across).max(0.0), (height - down).max(0.0)]
    }

    pub(crate) fn main_gap(self) -> f32 {
        let gaps = self.common.gaps.get();
        self.grid().pixels(gaps[self.common.direction as usize])
    }

    pub(crate) fn cross_gap(self) -> f32 {
        let gaps = self.common.gaps.get();
        self.grid().pixels(gaps[1 - self.common.direction as usize])
    }

    pub(crate) fn width_by_ratio(self, height: f32) -> f32 {
        (height * self.ratio()).round()
    }

    pub(crate) fn height_by_ratio(self, width: f32) -> f32 {
        (width / self.ratio()).round()
    }

    pub(crate) fn apply_ratio(self, [width, height]: [f32; 2]) -> [f32; 2] {
        if self.ratio() <= 0.0 || width.is_nan() == height.is_nan() {
            return [width, height];
        }
        if width.is_nan() {
            [self.width_by_ratio(height), height]
        } else {
            [width, self.height_by_ratio(width)]
        }
    }

    pub(crate) fn has_insets(self) -> bool {
        let has_any = |rare: &Rare| rare.says_any(Side::Left, Side::Bottom);
        self.rare().is_some_and(has_any)
    }

    #[inline(never)]
    pub(crate) fn relative_offset(self, whole: [f32; 2]) -> [f32; 2] {
        let (before, after) = (self.insets_before(whole), self.insets_after(whole));
        [0, 1].map(|axis| or_if_nan(before[axis], or_if_nan(-after[axis], 0.0)))
    }

    fn is_rounded_by(self, value: f32, is_fraction: bool, whole: f32) -> f32 {
        let scale = if is_fraction {
            whole
        } else {
            self.grid().scale
        };
        (self.resolve(value, is_fraction, whole) - value * scale).abs()
    }

    pub(crate) fn main_size_rounded_by(self, axis: usize, whole: f32) -> f32 {
        let basis = Side::Basis as usize - Side::MinWidth as usize;
        let rare = (self.rare()).filter(|rare| !rare.lengths[basis].is_nan());
        let (length, is_fraction) = if let Some(rare) = rare {
            (rare.lengths[basis], rare.fractions & 1 << basis != 0)
        } else {
            let is_fraction = self.common.size_fractions & 1 << axis != 0;
            (self.common.size[axis], is_fraction)
        };
        self.is_rounded_by(length, is_fraction, whole)
    }

    pub(crate) fn main_gap_rounded_by(self) -> f32 {
        let gaps = self.common.gaps.get();
        self.is_rounded_by(gaps[self.common.direction as usize], false, 0.0)
    }
}

//! Whole pixels. Everything a layout works out is a number of them, so that a box is as large and
//! what is in it at the same distances wherever the box is.

use std::ops::Deref;

use crate::style::{BASIS, INSET_END, INSET_START, Style, or_if_nan};

// Texts give their height as so many lines, a product that may be a little over a whole number.
const HEIGHT_SLACK: f32 = 1.0 / 256.0;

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

    pub(crate) fn pixels_that_fit_width(self, points: f32) -> f32 {
        let pixels = (points * self.scale).ceil();
        if self.points(pixels) < points {
            pixels + 1.0
        } else {
            pixels
        }
    }

    pub(crate) fn pixels_that_fit_height(self, points: f32) -> f32 {
        (points * self.scale - HEIGHT_SLACK).ceil()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PixelStyle<'a> {
    style: &'a Style,
    grid: Grid,
}

impl Deref for PixelStyle<'_> {
    type Target = Style;

    fn deref(&self) -> &Style {
        self.style
    }
}

impl<'a> PixelStyle<'a> {
    pub(crate) fn new(style: &'a Style, grid: Grid) -> Self {
        Self { style, grid }
    }

    pub(crate) fn resolve(self, at: usize, whole: f32) -> f32 {
        let value = self.style.lengths.values[at];
        if self.style.is_fraction(at) {
            (value * whole).round()
        } else {
            self.grid.pixels(value)
        }
    }

    pub(crate) fn resolve_pair(self, at: usize, whole: [f32; 2]) -> [f32; 2] {
        [self.resolve(at, whole[0]), self.resolve(at + 1, whole[1])]
    }

    pub(crate) fn pads(self) -> [f32; 4] {
        self.style.padding.map(|side| self.grid.pixels(side))
    }

    pub(crate) fn padding_size(self) -> [f32; 2] {
        let [left, top, right, bottom] = self.pads();
        [left + right, top + bottom]
    }

    pub(crate) fn gap_size(self) -> f32 {
        self.grid.pixels(self.style.gap)
    }

    pub(crate) fn width_by_ratio(self, height: f32) -> f32 {
        (height * self.style.ratio).round()
    }

    pub(crate) fn height_by_ratio(self, width: f32) -> f32 {
        (width / self.style.ratio).round()
    }

    pub(crate) fn apply_ratio(self, [width, height]: [f32; 2]) -> [f32; 2] {
        if self.style.ratio <= 0.0 || width.is_nan() == height.is_nan() {
            return [width, height];
        }
        if width.is_nan() {
            [self.width_by_ratio(height), height]
        } else {
            [width, self.height_by_ratio(width)]
        }
    }

    pub(crate) fn relative_offset(self, whole: [f32; 2]) -> [f32; 2] {
        let (before, after) = (
            self.resolve_pair(INSET_START, whole),
            self.resolve_pair(INSET_END, whole),
        );
        [0, 1].map(|axis| or_if_nan(before[axis], or_if_nan(-after[axis], 0.0)))
    }

    pub(crate) fn rounded_by(self, size: usize, whole: f32) -> f32 {
        let has_basis = !self.style.is_auto(BASIS);
        let at = if has_basis { BASIS } else { size };
        let value = self.style.lengths.values[at];
        let exact = if self.style.is_fraction(at) {
            value * whole
        } else {
            value * self.grid.scale
        };
        (self.resolve(at, whole) - exact).abs()
    }

    pub(crate) fn gap_rounded_by(self) -> f32 {
        (self.gap_size() - self.style.gap * self.grid.scale).abs()
    }
}

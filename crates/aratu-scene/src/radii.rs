//! How round the corners of a box are, in the bits that styles have for it. `radii_in` of the shaders
//! reads them, next to two flags and a number of the style.

use std::fmt;

use bytemuck::{Pod, Zeroable};

use crate::Corners;

const BITS: u32 = 11;
// Of a corner that stays square whatever radius the box gets.
const SQUARE: u64 = (1 << BITS) - 1;
const MOST: u64 = SQUARE - 1;
const ONE_AT_EACH: u64 = 1 | (1 << BITS) | (1 << (2 * BITS)) | (1 << (3 * BITS));
const CODES: u64 = SQUARE * ONE_AT_EACH;
const SCALE_AT: u32 = 4 * BITS;
const LARGEST_SCALE: u64 = 3;

/// The radius of each corner of a box, up to 4,092 points. Those of less than 64 are kept to 1/32
/// of a point.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Radii(u64);

const fn points_in_a_step(scale: u64) -> f32 {
    (1 << (2 * scale)) as f32 / 32.0
}

const fn scale_for(radius: f32) -> u64 {
    let mut scale = 0;
    while scale < LARGEST_SCALE && radius > MOST as f32 * points_in_a_step(scale) {
        scale += 1;
    }
    scale
}

const fn code_of(radius: f32, scale: u64) -> u64 {
    let steps = (radius / points_in_a_step(scale) + 0.5) as u64;
    if steps > MOST { MOST } else { steps }
}

const fn has(corners: Corners, corner: u32) -> bool {
    (corners.bits() >> corner) & 1 != 0
}

impl Radii {
    pub const NONE: Self = Self(0);

    pub const fn all(radius: f32) -> Self {
        let scale = scale_for(radius);
        Self((code_of(radius, scale) * ONE_AT_EACH) | (scale << SCALE_AT))
    }

    /// Creates them from those at the top left, top right, bottom left and bottom right.
    pub const fn each(radii: [f32; 4]) -> Self {
        let largest = radii[0].max(radii[1]).max(radii[2].max(radii[3]));
        let scale = scale_for(largest);
        let mut bits = scale << SCALE_AT;
        let mut corner = 0;
        while corner < 4 {
            bits |= code_of(radii[corner as usize], scale) << (corner * BITS);
            corner += 1;
        }
        Self(bits)
    }

    const fn code(self, corner: u32) -> u64 {
        (self.0 >> (corner * BITS)) & SQUARE
    }

    const fn square_codes(self) -> u64 {
        let mut codes = 0;
        let mut corner = 0;
        while corner < 4 {
            if self.code(corner) == SQUARE {
                codes |= SQUARE << (corner * BITS);
            }
            corner += 1;
        }
        codes
    }

    /// The left corners as round as the right ones were, and the other way around.
    #[must_use]
    pub const fn mirrored(self) -> Self {
        let left = SQUARE | SQUARE << (2 * BITS);
        let right = left << BITS;
        Self((self.0 & !CODES) | (self.0 & left) << BITS | (self.0 & right) >> BITS)
    }

    /// Gives a radius to all corners but those that `only` left square.
    pub const fn radius(self, radius: f32) -> Self {
        let all = Self::all(radius);
        if self.0 == 0 {
            return all;
        }
        let square = self.square_codes();
        Self((all.0 & !square) | square)
    }

    /// Gives a radius to these corners, which are square no more.
    pub const fn with(self, corners: Corners, radius: f32) -> Self {
        let mut radii = self.to_array();
        let mut corner = 0;
        while corner < 4 {
            if has(corners, corner) {
                radii[corner as usize] = radius;
            }
            corner += 1;
        }
        Self::each(radii).squared_as(self, corners)
    }

    const fn squared_as(self, before: Self, but: Corners) -> Self {
        let mut square = before.square_codes();
        let mut corner = 0;
        while corner < 4 {
            if has(but, corner) {
                square &= !(SQUARE << (corner * BITS));
            }
            corner += 1;
        }
        Self(self.0 | square)
    }

    /// Leaves the others square, also when they get another radius.
    pub const fn only(self, corners: Corners) -> Self {
        let largest = code_of(self.largest(), self.scale());
        let mut bits = self.scale() << SCALE_AT;
        let mut corner = 0;
        while corner < 4 {
            let code = match self.code(corner) {
                _ if !has(corners, corner) => SQUARE,
                SQUARE => largest,
                code => code,
            };
            bits |= code << (corner * BITS);
            corner += 1;
        }
        Self(bits)
    }

    const fn scale(self) -> u64 {
        self.0 >> SCALE_AT
    }

    /// Returns those at the top left, top right, bottom left and bottom right.
    pub const fn to_array(self) -> [f32; 4] {
        let step = points_in_a_step(self.scale());
        let mut radii = [0.0; 4];
        let mut corner = 0;
        while corner < 4 {
            let code = self.code(corner);
            if code != SQUARE {
                radii[corner as usize] = code as f32 * step;
            }
            corner += 1;
        }
        radii
    }

    pub const fn largest(self) -> f32 {
        let [first, second, third, last] = self.to_array();
        first.max(second).max(third.max(last))
    }

    /// Returns whether no corner is round.
    pub const fn are_none(self) -> bool {
        self.0 & CODES == 0 || self.largest() == 0.0
    }

    /// Returns the radius of all corners, if they have the same.
    pub fn alike(self) -> Option<f32> {
        let first = self.code(0);
        if self.0 & CODES == first * ONE_AT_EACH && first != SQUARE {
            return Some(first as f32 * points_in_a_step(self.scale()));
        }
        let radii = self.to_array();
        (radii == [radii[0]; 4]).then_some(radii[0])
    }

    pub fn map(self, change: impl Fn(f32) -> f32) -> Self {
        Self::each(self.to_array().map(change))
    }

    /// Returns the radii in a box of this size. As in CSS, where two do not fit on a side all of
    /// them are smaller, by the same part.
    pub fn within(self, [width, height]: [f32; 2]) -> [f32; 4] {
        let radii = self.to_array();
        let [top_left, top_right, bottom_left, bottom_right] = radii;
        let across = f32::max(top_left + top_right, bottom_left + bottom_right);
        let down = f32::max(top_left + bottom_left, top_right + bottom_right);
        if across <= width && down <= height {
            return radii;
        }
        let part = f32::min(width / across, height / down).max(0.0);
        radii.map(|radius| radius * part)
    }
}

impl fmt::Debug for Radii {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("Radii")
            .field(&self.to_array())
            .finish()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Pod, Zeroable)]
pub(crate) struct Rounding {
    low: u32,
    high_and_flags: u16,
    number: u16,
}

impl Rounding {
    const FLAG_BITS: u32 = 2;

    pub(crate) const fn new(flags: u16, number: u16) -> Self {
        assert!(flags < 1 << Self::FLAG_BITS);
        Self {
            low: 0,
            high_and_flags: flags,
            number,
        }
    }

    pub(crate) const fn radii(self) -> Radii {
        let high = (self.high_and_flags >> Self::FLAG_BITS) as u64;
        Radii((high << 32) | self.low as u64)
    }

    pub(crate) const fn with_radii(self, Radii(bits): Radii) -> Self {
        Self {
            low: bits as u32,
            high_and_flags: (((bits >> 32) as u16) << Self::FLAG_BITS) | self.flags(),
            ..self
        }
    }

    pub(crate) const fn with_number(self, number: u16) -> Self {
        Self { number, ..self }
    }

    pub(crate) const fn flags(self) -> u16 {
        self.high_and_flags & ((1 << Self::FLAG_BITS) - 1)
    }

    pub(crate) const fn number(self) -> u16 {
        self.number
    }
}

impl fmt::Debug for Rounding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts = (self.radii(), self.flags(), self.number());
        fmt::Debug::fmt(&parts, formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_corner_keeps_its_radius() {
        let radii = [18.0, 4.5, 0.0, 63.9375];
        assert_eq!(Radii::each(radii).to_array(), radii);
        assert_eq!(Radii::each(radii).largest(), 63.9375);
        for (radius, step) in [(0.3, 0.032), (64.0, 0.125), (300.2, 0.5), (2_000.7, 2.0)] {
            let kept = Radii::all(radius).to_array();
            assert!(kept.iter().all(|kept| (kept - radius).abs() <= step / 2.0));
        }
        assert_eq!(Radii::all(-3.0), Radii::NONE);
        assert_eq!(Radii::all(1e9).largest(), 4_092.0);
        assert_eq!(Radii::all(f32::NAN), Radii::NONE);
    }

    #[test]
    fn in_a_mirror_the_left_corners_are_the_right_ones() {
        let bubble = Radii::each([18.0, 4.5, 0.0, 63.5]);
        assert_eq!(bubble.mirrored().to_array(), [4.5, 18.0, 63.5, 0.0]);
        assert_eq!(bubble.mirrored().mirrored(), bubble);
        assert_eq!(Radii::all(300.0).mirrored(), Radii::all(300.0));
        let left = Radii::all(8.0).only(Corners::LEFT);
        assert_eq!(left.mirrored(), Radii::all(8.0).only(Corners::RIGHT));
        assert_eq!(left.mirrored().radius(3.0).to_array(), [0.0, 3.0, 0.0, 3.0]);
    }

    #[test]
    fn some_corners_get_another_radius() {
        let bubble = Radii::all(18.0).with(Corners::BOTTOM_RIGHT, 4.0);
        assert_eq!(bubble.to_array(), [18.0, 18.0, 18.0, 4.0]);
        let sheet = Radii::all(38.0).with(Corners::BOTTOM, 54.0);
        assert_eq!(sheet.to_array(), [38.0, 38.0, 54.0, 54.0]);
        let larger = sheet.with(Corners::TOP_LEFT, 100.0);
        assert_eq!(larger.to_array(), [100.0, 38.0, 54.0, 54.0]);
        assert_eq!(sheet.radius(9.0), Radii::all(9.0));
    }

    #[test]
    fn a_corner_left_square_is_so_until_it_is_rounded_by_name() {
        let top = Radii::all(12.0).only(Corners::TOP);
        assert_eq!(top.to_array(), [12.0, 12.0, 0.0, 0.0]);
        assert_eq!(top.radius(20.0).to_array(), [20.0, 20.0, 0.0, 0.0]);
        assert_eq!(top.radius(0.0).radius(5.0).to_array(), [5.0, 5.0, 0.0, 0.0]);
        let named = top.with(Corners::BOTTOM_LEFT, 3.0);
        assert_eq!(named.to_array(), [12.0, 12.0, 3.0, 0.0]);
        assert_eq!(named.radius(8.0).to_array(), [8.0, 8.0, 8.0, 0.0]);
        assert_eq!(top.only(Corners::ALL), Radii::all(12.0));
        let before = Radii::NONE.only(Corners::BOTTOM).radius(7.0);
        assert_eq!(before.to_array(), [0.0, 0.0, 7.0, 7.0]);
    }

    #[test]
    fn it_is_known_when_no_corner_is_round_and_when_all_are_alike() {
        let square = Radii::NONE.only(Corners::TOP);
        assert!(square.are_none() && square.radius(9.0).only(Corners::NONE).are_none());
        assert_eq!(square.alike(), Some(0.0));
        assert_eq!(Radii::all(12.0).alike(), Some(12.0));
        assert_eq!(Radii::all(12.0).only(Corners::TOP).alike(), None);
        assert_eq!(Radii::each([1.0, 2.0, 3.0, 4.0]).alike(), None);
        assert!(!Radii::all(12.0).are_none());
    }

    #[test]
    fn radii_that_do_not_fit_get_smaller_by_the_same_part() {
        let pill = Radii::all(80.0);
        assert_eq!(pill.within([100.0, 50.0]), [25.0; 4]);
        assert_eq!(pill.within([400.0, 200.0]), [80.0; 4]);
        let quarter = Radii::NONE.with(Corners::TOP_LEFT, 100.0);
        assert_eq!(quarter.within([100.0, 100.0]), [100.0, 0.0, 0.0, 0.0]);
        let uneven = Radii::each([60.0, 60.0, 0.0, 30.0]);
        assert_eq!(uneven.within([60.0, 200.0]), [30.0, 30.0, 0.0, 15.0]);
        assert_eq!(pill.within([0.0, 50.0]), [0.0; 4]);
        assert_eq!(pill.within([-4.0, 50.0]), [0.0; 4]);
    }

    #[test]
    fn a_style_keeps_radii_flags_and_a_number_apart() {
        assert_eq!(size_of::<Rounding>(), 8);
        let radii = Radii::each([2_047.0, 3.0, 900.0, 4_092.0]);
        for flags in 0..4 {
            let kept = Rounding::new(flags, 54_321).with_radii(radii);
            assert_eq!((kept.flags(), kept.number()), (flags, 54_321));
            assert_eq!(kept.radii(), radii);
            assert_eq!(kept.with_radii(Radii::NONE), Rounding::new(flags, 54_321));
        }
    }
}

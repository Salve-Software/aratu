//! The style of an element, for the rules that lay it out.

use crate::arrange::{Extent, Room, Size};
use crate::style::{
    Align, Axis, Justify, Length, Lengths, Scrolls, Shrink, Side, Spaces, or_if_nan,
};
use crate::styles::{Common, Rare, Styles};

/// The style of an element that is laid out. Lengths are in points, and NaN where the element does not
/// say them, or says a fraction of something that is NaN.
#[derive(Clone, Copy)]
pub struct StyleRef<'a> {
    common: &'a Common,
    rare: Option<&'a Rare>,
}

impl Styles {
    pub(crate) fn said_by(&self, node: usize) -> StyleRef<'_> {
        let common = self.common(node);
        StyleRef {
            common,
            rare: self.rare_of(common),
        }
    }
}

impl StyleRef<'_> {
    /// Returns one of the lengths. A padding and a gap are in points, as `padding` and `gaps` tell.
    pub fn length(&self, side: Side) -> Length {
        let at = side as usize;
        let (value, is_fraction) = if at < Self::SIZES {
            (
                self.common.size[at],
                self.common.size_fractions & 1 << at != 0,
            )
        } else if let Some(space) = at.checked_sub(Side::PaddingLeft as usize) {
            let (padding, gaps) = (self.padding(), self.gaps());
            (*Spaces { padding, gaps }.at(space), false)
        } else if let Some(rare) = self.rare {
            let at = at - Self::SIZES;
            (rare.lengths[at], rare.fractions & 1 << at != 0)
        } else {
            (Lengths::UNSET.values[at], false)
        };
        match is_fraction {
            true => Length::Fraction(value),
            false if value.is_nan() => Length::Auto,
            false => Length::Points(value),
        }
    }

    const SIZES: usize = Side::MinWidth as usize;

    pub fn size(&self, whole: [f32; 2]) -> [f32; 2] {
        let [width, height] = self.common.size;
        match self.common.size_fractions {
            0 => [width, height],
            1 => [width * whole[0], height],
            2 => [width, height * whole[1]],
            _ => [width * whole[0], height * whole[1]],
        }
    }

    /// Whether it says a width and a height.
    pub fn has_size(&self) -> [bool; 2] {
        self.common.size.map(|side| !side.is_nan())
    }

    fn rare_lengths<const COUNT: usize>(&self, first: Side, whole: [f32; COUNT]) -> [f32; COUNT] {
        let Some(rare) = self.rare else {
            return const { [f32::NAN; COUNT] };
        };
        let first = first as usize - Self::SIZES;
        std::array::from_fn(|at| {
            let value = rare.lengths[first + at];
            if rare.fractions & 1 << (first + at) != 0 {
                value * whole[at]
            } else {
                value
            }
        })
    }

    pub fn least(&self, whole: [f32; 2]) -> [f32; 2] {
        self.rare_lengths(Side::MinWidth, whole)
    }

    pub fn most(&self, whole: [f32; 2]) -> [f32; 2] {
        self.rare_lengths(Side::MaxWidth, whole)
    }

    pub fn basis(&self, whole: f32) -> f32 {
        let [basis] = self.rare_lengths(Side::Basis, [whole]);
        basis
    }

    /// Returns the insets from the left clockwise.
    pub fn insets(&self, [width, height]: [f32; 2]) -> [f32; 4] {
        self.rare_lengths(Side::Left, [width, height, width, height])
    }

    /// Returns the margins from the left clockwise, which are NaN where they are automatic.
    pub fn margins(&self, width: f32) -> [f32; 4] {
        if self.rare.is_none() {
            return [0.0; 4];
        }
        self.rare_lengths(Side::MarginLeft, [width; 4])
    }

    fn by_ratio(&self, [width, height]: [f32; 2]) -> [f32; 2] {
        let ratio = self.ratio();
        if ratio > 0.0 {
            [
                or_if_nan(width, height * ratio),
                or_if_nan(height, width / ratio),
            ]
        } else {
            [width, height]
        }
    }

    // Leaves a side alone that is given, or not known.
    pub(crate) fn clamp(&self, size: Size, room: Room, whole: [f32; 2]) -> Size {
        self.clamped(size.into(), room, whole).into()
    }

    fn clamped(&self, size: [f32; 2], room: Room, whole: [f32; 2]) -> [f32; 2] {
        let [least, most] = [self.least(whole), self.most(whole)];
        let (least, most) = (self.by_ratio(least), self.by_ratio(most));
        let [left, top, right, bottom] = self.padding();
        let edges = [left + right, top + bottom];
        let sides = [room.width(), room.height()];
        std::array::from_fn(|axis| match sides[axis] {
            Extent::Exact(_) => size[axis],
            _ if size[axis].is_nan() => size[axis],
            _ => (size[axis].min(most[axis]))
                .max(least[axis])
                .max(edges[axis]),
        })
    }

    // Makes of a room for the element the one that it leaves to its content.
    pub(crate) fn narrow(&self, room: Room, whole: [f32; 2]) -> Room {
        let given = [room.width(), room.height()].map(|side| match side {
            Extent::Exact(size) => size,
            _ => f32::NAN,
        });
        let own = self.size(whole);
        let own = [0, 1].map(|axis| or_if_nan(given[axis], own[axis]));
        let own = self.by_ratio(self.clamped(own, room, whole));
        let own = self.clamped(own, room, whole);
        let most = self.by_ratio(self.most(whole));
        let along = |axis: usize, side| match side {
            _ if !own[axis].is_nan() => Extent::Exact(own[axis]),
            Extent::AtMost(room) => Extent::AtMost(room.min(most[axis])),
            Extent::Free if !most[axis].is_nan() => Extent::AtMost(most[axis]),
            side => side,
        };
        Room::new(along(0, room.width()), along(1, room.height()))
    }

    /// Whether it says any length but its size.
    pub fn has_rare_lengths(&self) -> bool {
        self.rare.is_some()
    }

    fn says_any(&self, first: Side, last: Side) -> bool {
        let sides = (2 << (last as u16 - first as u16)) - 1;
        self.rare
            .is_some_and(|rare| rare.given >> first as u16 & sides != 0)
    }

    /// Whether it says a least or a greatest width or height.
    pub fn has_limits(&self) -> bool {
        self.says_any(Side::MinWidth, Side::MaxHeight)
    }

    pub fn has_margins(&self) -> bool {
        self.says_any(Side::MarginLeft, Side::MarginBottom)
    }

    /// Whether it says how far it is from any side of the element around it.
    pub fn has_insets(&self) -> bool {
        self.says_any(Side::Left, Side::Bottom)
    }

    /// Whether it says any length but its size as a fraction of what is around it.
    pub fn has_rare_fractions(&self) -> bool {
        self.rare.is_some_and(|rare| rare.fractions != 0)
    }

    /// Whether it says any of its lengths as a fraction of what is around it.
    pub fn has_fractions(&self) -> bool {
        self.common.size_fractions != 0 || self.rare.is_some_and(|rare| rare.fractions != 0)
    }

    /// Whether it says any of its paddings as a fraction of the width around it.
    pub fn has_padding_fractions(&self) -> bool {
        self.rare.is_some_and(Rare::has_padding_fractions)
    }

    /// Whether it says any of its gaps as a fraction of the room in it.
    pub fn has_gap_fractions(&self) -> bool {
        self.rare.is_some_and(Rare::has_gap_fractions)
    }

    /// Returns the padding from the left clockwise. A fraction in it is what `resolve_padding` made of
    /// it, and nothing before.
    pub fn padding(&self) -> [f32; 4] {
        self.common.padding.get()
    }

    /// Returns what is between columns, and between rows. A fraction is what `resolve_gaps` made of
    /// it, and nothing before.
    pub fn gaps(&self) -> [f32; 2] {
        self.common.gaps.get()
    }

    pub fn grow(&self) -> f32 {
        self.common.grow
    }

    pub fn shrink(&self) -> Shrink {
        self.common.shrink
    }

    /// Returns the width for a height of one, or zero.
    pub fn ratio(&self) -> f32 {
        self.rare.map_or(0.0, |rare| rare.ratio)
    }

    pub fn direction(&self) -> Axis {
        self.common.direction
    }

    pub fn is_reversed(&self) -> bool {
        self.common.reversed
    }

    pub fn wraps(&self) -> bool {
        self.common.wraps
    }

    pub fn justify(&self) -> Justify {
        self.common.justify
    }

    pub fn align(&self) -> Align {
        self.common.align
    }

    pub fn align_self(&self) -> Option<Align> {
        self.common.align_self
    }

    pub fn scrolls(&self) -> Scrolls {
        self.common.scrolls
    }

    pub fn is_absolute(&self) -> bool {
        self.common.absolute
    }
}

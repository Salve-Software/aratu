#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Axis {
    #[default]
    Horizontal,
    Vertical,
}

impl Axis {
    /// Returns the axis a movement goes along the most; vertical on a tie.
    pub fn dominant(x: f32, y: f32) -> Self {
        if x.abs() > y.abs() {
            Self::Horizontal
        } else {
            Self::Vertical
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }

    /// Returns the component of `(x, y)` along the axis.
    pub fn component(self, x: f32, y: f32) -> f32 {
        match self {
            Self::Horizontal => x,
            Self::Vertical => y,
        }
    }
}

/// A length: set by the content, in points, or a fraction of the parent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Length {
    #[default]
    Auto,
    Points(f32),
    Fraction(f32),
}

/// The lengths of a style. A margin that is `Auto` takes what is left of the room. A fraction of a
/// margin or a padding is of the width of the parent, and one of a gap of the element itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Side {
    Width,
    Height,
    MinWidth,
    MinHeight,
    MaxWidth,
    MaxHeight,
    Left,
    Top,
    Right,
    Bottom,
    Basis,
    MarginLeft,
    MarginTop,
    MarginRight,
    MarginBottom,
    PaddingLeft,
    PaddingTop,
    PaddingRight,
    PaddingBottom,
    ColumnGap,
    RowGap,
}

impl Side {
    pub const MARGINS: [Self; 4] = [
        Self::MarginLeft,
        Self::MarginTop,
        Self::MarginRight,
        Self::MarginBottom,
    ];
    pub const PADDINGS: [Self; 4] = [
        Self::PaddingLeft,
        Self::PaddingTop,
        Self::PaddingRight,
        Self::PaddingBottom,
    ];
    pub const GAPS: [Self; 2] = [Self::ColumnGap, Self::RowGap];
}

/// Which ways a box scrolls what is in it. One that goes both ways has as much room inside as its
/// children take: a column as the widest of them, and a row as the tallest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Scrolls {
    #[default]
    Nowhere,
    Horizontally,
    Vertically,
    BothWays,
}

impl Scrolls {
    pub fn is_any(self) -> bool {
        self != Self::Nowhere
    }

    pub fn goes_along(self, axis: Axis) -> bool {
        self as u8 & 1 << axis as u8 != 0
    }
}

impl From<Axis> for Scrolls {
    fn from(axis: Axis) -> Self {
        match axis {
            Axis::Horizontal => Self::Horizontally,
            Axis::Vertical => Self::Vertically,
        }
    }
}

/// How children align on the cross axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
    Baseline,
}

/// How children are distributed on the main axis when there is room left. Those that do not fit go
/// past the start with `End`, and past the end with `SafeEnd`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    SafeEnd,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// The lengths of a style, by `Side`; NaN when automatic.
#[derive(Clone, Copy, Debug)]
pub struct Lengths {
    pub(crate) values: [f32; Style::LENGTHS],
    pub(crate) fractions: u16,
    pub(crate) given: u16,
}

impl Lengths {
    pub(crate) const UNSET: Self = {
        let mut values = [0.0; Style::LENGTHS];
        let mut side = 0;
        while side < Side::MarginLeft as usize {
            values[side] = f32::NAN;
            side += 1;
        }
        Self {
            values,
            fractions: 0,
            given: 0,
        }
    };
}

impl Default for Lengths {
    fn default() -> Self {
        Self::UNSET
    }
}

impl PartialEq for Lengths {
    fn eq(&self, other: &Self) -> bool {
        let same = |(a, b): (&f32, &f32)| a == b || (a.is_nan() && b.is_nan());
        self.fractions == other.fractions && self.values.iter().zip(&other.values).all(same)
    }
}

/// The paddings and the gaps of a style, by `Side`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spaces {
    pub(crate) padding: [f32; 4],
    pub(crate) gaps: [f32; 2],
}

impl Spaces {
    pub(crate) fn at(&mut self, at: usize) -> &mut f32 {
        match at.checked_sub(4) {
            Some(axis) => &mut self.gaps[axis],
            None => &mut self.padding[at],
        }
    }
}

/// Which paddings and gaps of a style are fractions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpaceFractions(u8);

impl SpaceFractions {
    const NONE: Self = Self(0);
    const PADDINGS: u8 = 0b1111;

    pub(crate) fn has_any(self) -> bool {
        self != Self::NONE
    }

    pub(crate) fn has(self, at: usize) -> bool {
        self.0 & 1 << at != 0
    }

    pub(crate) fn has_padding(self) -> bool {
        self.0 & Self::PADDINGS != 0
    }

    pub(crate) fn has_gaps(self) -> bool {
        self.0 & !Self::PADDINGS != 0
    }

    fn set(&mut self, at: usize, is_fraction: bool) {
        self.0 = self.0 & !(1 << at) | u8::from(is_fraction) << at;
    }
}

pub(crate) fn or_if_nan(size: f32, or: f32) -> f32 {
    if size.is_nan() { or } else { size }
}

/// How much a node shrinks in a line that is too full. One that does not say keeps a size that is in
/// points, and gives way with any other.
#[derive(Clone, Copy, Debug)]
pub struct Shrink(f32);

impl Shrink {
    pub const BY_SIZE: Self = Self(f32::NAN);

    pub fn factor(self) -> Option<f32> {
        Some(self.0).filter(|factor| !factor.is_nan())
    }
}

impl Default for Shrink {
    fn default() -> Self {
        Self::BY_SIZE
    }
}

impl From<f32> for Shrink {
    fn from(factor: f32) -> Self {
        Self(factor)
    }
}

impl PartialEq for Shrink {
    fn eq(&self, other: &Self) -> bool {
        self.factor() == other.factor()
    }
}

/// How a node lies in the column around it, whose padding and gap are for what says nothing of this. In a
/// row, and in a column that wraps or is reversed, it says nothing either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Joins {
    #[default]
    Nothing,
    /// There is no gap between it and one before or after it that joins others too, as a line between rows.
    /// An absolute one is there only while what it is in is right under one that goes to the edges.
    Neighbors,
    /// It covers the padding at both sides as well, and that above the first and under the last one, unless the
    /// column scrolls along them.
    Edges,
}

/// The layout style of a node. A ratio of zero is none, `max_content` lets an absolute node be wider
/// than its parent, and `relative` only says that a node is painted over the ones before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub lengths: Lengths,
    pub spaces: Spaces,
    pub grow: f32,
    pub shrink: Shrink,
    pub ratio: f32,
    pub direction: Axis,
    pub reversed: bool,
    pub justify: Justify,
    pub align: Align,
    pub align_self: Option<Align>,
    pub scrolls: Scrolls,
    pub wraps: bool,
    pub absolute: bool,
    pub relative: bool,
    pub max_content: bool,
    pub hidden: bool,
    pub space_fractions: SpaceFractions,
}

impl Default for Style {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Style {
    pub(crate) const LENGTHS: usize = Side::MarginBottom as usize + 1;

    pub(crate) const DEFAULT: Self = Self {
        lengths: Lengths::UNSET,
        spaces: Spaces {
            padding: [0.0; 4],
            gaps: [0.0; 2],
        },
        grow: 0.0,
        shrink: Shrink::BY_SIZE,
        ratio: 0.0,
        direction: Axis::Horizontal,
        reversed: false,
        justify: Justify::Start,
        align: Align::Stretch,
        align_self: None,
        scrolls: Scrolls::Nowhere,
        wraps: false,
        absolute: false,
        relative: false,
        max_content: false,
        hidden: false,
        space_fractions: SpaceFractions::NONE,
    };

    pub fn new(direction: Axis) -> Self {
        Self {
            direction,
            ..Self::default()
        }
    }

    pub fn length(&self, side: Side) -> Length {
        let at = side as usize;
        let (value, is_fraction) = match at.checked_sub(Self::LENGTHS) {
            None => {
                let is_fraction = self.lengths.fractions & 1 << at != 0;
                (self.lengths.values[at], is_fraction)
            }
            Some(at) => (*{ self.spaces }.at(at), self.space_fractions.has(at)),
        };
        match is_fraction {
            true => Length::Fraction(value),
            false if value.is_nan() => Length::Auto,
            false => Length::Points(value),
        }
    }

    pub fn set(&mut self, side: Side, length: Length) {
        let at = side as usize;
        let (value, is_fraction) = match length {
            Length::Auto => (f32::NAN, false),
            Length::Points(points) => (points, false),
            Length::Fraction(part) => (part, true),
        };
        if let Some(at) = at.checked_sub(Self::LENGTHS) {
            *self.spaces.at(at) = or_if_nan(value, 0.0);
            self.space_fractions.set(at, is_fraction);
            self.lengths.given |= u16::from(is_fraction) << Self::LENGTHS;
            return;
        }
        let Lengths {
            values,
            fractions,
            given,
        } = &mut self.lengths;
        values[at] = value;
        *fractions = *fractions & !(1 << at) | u16::from(is_fraction) << at;
        let unset = Lengths::UNSET.values[at];
        let is_given = value != unset && !(value.is_nan() && unset.is_nan());
        *given = *given & !(1 << at) | u16::from(is_given) << at;
    }

    /// Sets the padding in points, from the left clockwise.
    #[inline]
    pub fn set_padding(&mut self, padding: [f32; 4]) {
        self.spaces.padding = padding;
        self.space_fractions.0 &= !SpaceFractions::PADDINGS;
    }

    /// Sets in points what is between columns, and between rows.
    pub fn set_gaps(&mut self, gaps: [f32; 2]) {
        self.spaces.gaps = gaps;
        self.space_fractions.0 &= SpaceFractions::PADDINGS;
    }

    /// Returns what is between columns, and between rows. A fraction counts for nothing.
    pub fn gaps(&self) -> [f32; 2] {
        Side::GAPS.map(|side| match self.length(side) {
            Length::Points(points) => points,
            Length::Auto | Length::Fraction(_) => 0.0,
        })
    }

    /// Whether it may be over its neighbors: absolute, moved by an inset, or pulled by a margin that
    /// is less than zero.
    pub fn may_cover(&self) -> bool {
        if self.absolute || !self.has_rare_lengths() {
            return self.absolute;
        }
        let insets = 0b1111 << Side::Left as usize;
        let margins = &self.lengths.values[Side::MarginLeft as usize..];
        self.lengths.given & insets != 0 || margins.iter().any(|margin| *margin < 0.0)
    }

    pub(crate) fn has_rare(&self) -> bool {
        self.has_rare_lengths() || self.ratio != 0.0 || self.max_content
    }

    // Whether it says more of its lengths than its size.
    pub(crate) fn has_rare_lengths(&self) -> bool {
        let sizes = 1 << Side::Width as usize | 1 << Side::Height as usize;
        self.lengths.given & !sizes != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_keeps_each_length_as_it_was_set() {
        let mut style = Style::default();
        let sides = [
            Side::Width,
            Side::Height,
            Side::MinWidth,
            Side::MaxHeight,
            Side::Left,
            Side::Bottom,
            Side::Basis,
        ];
        for (at, side) in sides.into_iter().enumerate() {
            let length = match at % 3 {
                0 => Length::Points(at as f32 - 2.0),
                1 => Length::Fraction(0.25 * at as f32),
                _ => Length::Auto,
            };
            style.set(side, Length::Points(7.0));
            style.set(side, length);
            assert_eq!(style.length(side), length, "{side:?}");
        }
        assert_eq!(style.length(Side::Top), Length::Auto);
        style.set(Side::Basis, Length::Auto);
        assert_eq!(style.length(Side::Basis), Length::Auto);
        assert_eq!(style.length(Side::Left), Length::Fraction(1.0));
        assert_eq!(style.length(Side::MarginLeft), Length::Points(0.0));
        style.set(Side::MarginLeft, Length::Auto);
        assert_eq!(style.length(Side::MarginLeft), Length::Auto);
    }

    #[test]
    fn a_padding_in_points_takes_the_place_of_fractions() {
        let mut style = Style::default();
        let sides = [Side::PaddingLeft, Side::PaddingBottom, Side::RowGap];
        let lengths = |style: &Style| sides.map(|side| style.length(side));
        for side in sides {
            style.set(side, Length::Fraction(0.5));
        }
        style.set(Side::PaddingTop, Length::Points(7.0));
        assert_eq!(lengths(&style), [Length::Fraction(0.5); 3]);
        assert_eq!(style.gaps(), [0.0; 2]);
        assert!(style.has_rare_lengths());
        style.set_padding([1.0, 2.0, 3.0, 4.0]);
        let [left, bottom] = [1.0, 4.0].map(Length::Points);
        assert_eq!(lengths(&style), [left, bottom, Length::Fraction(0.5)]);
        style.set(Side::RowGap, Length::Auto);
        assert_eq!(style.length(Side::RowGap), Length::Points(0.0));
    }
}

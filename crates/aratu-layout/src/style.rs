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
        match x.abs() > y.abs() {
            true => Self::Horizontal,
            false => Self::Vertical,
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

/// The lengths of a style. In each pair, the horizontal one comes first.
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

/// How children are distributed on the main axis when there is room left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    Between,
    Around,
    Evenly,
}

/// The lengths of a style, by `Side`; NaN when set by the content.
#[derive(Clone, Copy, Debug)]
pub struct Lengths {
    values: [f32; 11],
    fractions: u32,
}

impl Lengths {
    const AUTO: Self = Self {
        values: [f32::NAN; 11],
        fractions: 0,
    };
}

impl Default for Lengths {
    fn default() -> Self {
        Self::AUTO
    }
}

impl PartialEq for Lengths {
    fn eq(&self, other: &Self) -> bool {
        let same = |(a, b): (&f32, &f32)| a == b || (a.is_nan() && b.is_nan());
        self.fractions == other.fractions && self.values.iter().zip(&other.values).all(same)
    }
}

pub(crate) const SIZE: usize = Side::Width as usize;
pub(crate) const MIN: usize = Side::MinWidth as usize;
pub(crate) const MAX: usize = Side::MaxWidth as usize;
pub(crate) const INSET_START: usize = Side::Left as usize;
pub(crate) const INSET_END: usize = Side::Right as usize;
pub(crate) const BASIS: usize = Side::Basis as usize;

pub(crate) fn or_if_nan(size: f32, or: f32) -> f32 {
    match size.is_nan() {
        true => or,
        false => size,
    }
}

/// The layout style of a node. The padding is left, top, right and bottom; an aspect ratio of zero
/// means none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub lengths: Lengths,
    pub padding: [f32; 4],
    pub gap: f32,
    pub grow: f32,
    pub shrink: f32,
    pub ratio: f32,
    pub direction: Axis,
    pub justify: Justify,
    pub align: Align,
    pub align_self: Option<Align>,
    pub scrolls: Option<Axis>,
    pub wraps: bool,
    pub absolute: bool,
    pub hidden: bool,
    pub margin_auto: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Style {
    const DEFAULT: Self = Self {
        lengths: Lengths::AUTO,
        padding: [0.0; 4],
        gap: 0.0,
        grow: 0.0,
        shrink: 0.0,
        ratio: 0.0,
        direction: Axis::Horizontal,
        justify: Justify::Start,
        align: Align::Stretch,
        align_self: None,
        scrolls: None,
        wraps: false,
        absolute: false,
        hidden: false,
        margin_auto: false,
    };

    pub fn new(direction: Axis) -> Self {
        Self {
            direction,
            ..Self::default()
        }
    }

    pub fn length(&self, side: Side) -> Length {
        let at = side as usize;
        let value = self.lengths.values[at];
        match self.is_fraction(at) {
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
        let Lengths { values, fractions } = &mut self.lengths;
        values[at] = value;
        *fractions = *fractions & !(1 << at) | u32::from(is_fraction) << at;
    }

    fn is_fraction(&self, at: usize) -> bool {
        self.lengths.fractions & (1 << at) != 0
    }

    pub(crate) fn resolve(&self, at: usize, whole: f32) -> f32 {
        let value = self.lengths.values[at];
        if self.is_fraction(at) {
            value * whole
        } else {
            value
        }
    }

    pub(crate) fn resolve_pair(&self, at: usize, whole: [f32; 2]) -> [f32; 2] {
        match (self.lengths.fractions >> at) & 3 {
            0 => [self.lengths.values[at], self.lengths.values[at + 1]],
            _ => [self.resolve(at, whole[0]), self.resolve(at + 1, whole[1])],
        }
    }

    /// Returns the horizontal and the vertical padding.
    pub fn padding_size(&self) -> [f32; 2] {
        let [left, top, right, bottom] = self.padding;
        [left + right, top + bottom]
    }

    pub(crate) fn apply_ratio(&self, [width, height]: [f32; 2]) -> [f32; 2] {
        if self.ratio <= 0.0 || width.is_nan() == height.is_nan() {
            return [width, height];
        }
        match width.is_nan() {
            true => [height * self.ratio, height],
            false => [width, width / self.ratio],
        }
    }

    pub(crate) fn in_flow(&self) -> bool {
        !self.absolute && !self.hidden
    }

    pub(crate) fn is_auto(&self, at: usize) -> bool {
        self.lengths.values[at].is_nan()
    }

    pub(crate) fn has_insets(&self) -> bool {
        let insets = &self.lengths.values[INSET_START..BASIS];
        insets.iter().any(|inset| !inset.is_nan())
    }

    pub(crate) fn relative_offset(&self, whole: [f32; 2]) -> [f32; 2] {
        let (before, after) = (
            self.resolve_pair(INSET_START, whole),
            self.resolve_pair(INSET_END, whole),
        );
        [0, 1].map(|axis| or_if_nan(before[axis], or_if_nan(-after[axis], 0.0)))
    }

    pub(crate) fn stretches(&self, parent: &Self, axis: usize) -> bool {
        let align = self.align_self.unwrap_or(parent.align);
        align == Align::Stretch && !self.margin_auto && self.is_auto(SIZE + axis)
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
    }

    #[test]
    fn a_part_of_what_is_not_known_is_not_known() {
        let mut style = Style::default();
        style.set(Side::Width, Length::Fraction(0.5));
        assert_eq!(style.resolve(SIZE, 30.0), 15.0);
        assert!(style.resolve(SIZE, f32::NAN).is_nan());
        assert!(style.resolve(SIZE + 1, 30.0).is_nan());
    }

    #[test]
    fn a_style_takes_less_than_a_hundred_bytes() {
        assert!(size_of::<Style>() <= 96, "{}", size_of::<Style>());
    }
}

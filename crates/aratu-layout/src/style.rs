//! What a box asks of its layout, packed: every node has one.

/// Across the screen, or down it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Axis {
    #[default]
    Across,
    Down,
}

/// A length as it was asked for: whatever the content takes, points, or a part of the parent's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Length {
    #[default]
    Auto,
    Points(f32),
    Part(f32),
}

/// The lengths a style has, each pair with what goes across before what goes down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Side {
    Width,
    Height,
    LeastWidth,
    LeastHeight,
    MostWidth,
    MostHeight,
    Left,
    Top,
    Right,
    Bottom,
    Basis,
}

/// Where the children of a row or a column sit across it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
    Baseline,
}

/// Where the children of a row or a column sit along it, when they leave room.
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

const POINTS: u32 = 1;
const PART: u32 = 2;

/// The lengths of a style by side, packed: what each is takes two bits.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lengths {
    values: [f32; 11],
    kinds: u32,
}

pub(crate) const SIZE: usize = Side::Width as usize;
pub(crate) const LEAST: usize = Side::LeastWidth as usize;
pub(crate) const MOST: usize = Side::MostWidth as usize;
pub(crate) const BEFORE: usize = Side::Left as usize;
pub(crate) const AFTER: usize = Side::Right as usize;
pub(crate) const BASIS: usize = Side::Basis as usize;

/// A size, or another one if it is not known.
pub(crate) fn known(size: f32, or: f32) -> f32 {
    match size.is_nan() {
        true => or,
        false => size,
    }
}

/// How a box is laid out; the padding is left, top, right, bottom, and a ratio of zero is none.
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
        Self {
            lengths: Lengths::default(),
            padding: [0.0; 4],
            gap: 0.0,
            grow: 0.0,
            shrink: 0.0,
            ratio: 0.0,
            direction: Axis::Across,
            justify: Justify::Start,
            align: Align::Stretch,
            align_self: None,
            scrolls: None,
            wraps: false,
            absolute: false,
            hidden: false,
            margin_auto: false,
        }
    }
}

impl Style {
    pub fn new(direction: Axis) -> Self {
        Self {
            direction,
            ..Self::default()
        }
    }

    pub fn length(&self, side: Side) -> Length {
        let at = side as usize;
        match self.kind(at) {
            POINTS => Length::Points(self.lengths.values[at]),
            PART => Length::Part(self.lengths.values[at]),
            _ => Length::Auto,
        }
    }

    pub fn set(&mut self, side: Side, length: Length) {
        let at = side as usize;
        let (kind, value) = match length {
            Length::Auto => (0, 0.0),
            Length::Points(points) => (POINTS, points),
            Length::Part(part) => (PART, part),
        };
        let Lengths { values, kinds } = &mut self.lengths;
        values[at] = value;
        *kinds = *kinds & !(3 << (2 * at)) | kind << (2 * at);
    }

    fn kind(&self, at: usize) -> u32 {
        (self.lengths.kinds >> (2 * at)) & 3
    }

    /// A length in points, NaN if the content decides or the whole it is a part of is not known.
    pub(crate) fn points(&self, at: usize, whole: f32) -> f32 {
        match self.kind(at) {
            POINTS => self.lengths.values[at],
            PART => self.lengths.values[at] * whole,
            _ => f32::NAN,
        }
    }

    pub(crate) fn pair(&self, at: usize, whole: [f32; 2]) -> [f32; 2] {
        match (self.lengths.kinds >> (2 * at)) & 15 {
            0 => [f32::NAN; 2],
            _ => [self.points(at, whole[0]), self.points(at + 1, whole[1])],
        }
    }

    /// What the sides of a box lose to padding, across and down.
    pub fn pads(&self) -> [f32; 2] {
        let [left, top, right, bottom] = self.padding;
        [left + right, top + bottom]
    }

    /// A width and a height with the one that is not known from the other, if there is a ratio.
    pub(crate) fn follow(&self, [width, height]: [f32; 2]) -> [f32; 2] {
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
        self.kind(at) == 0
    }

    pub(crate) fn has_insets(&self) -> bool {
        self.lengths.kinds & (0xff << (2 * BEFORE)) != 0
    }

    /// How far insets push a box in the flow from where it would be; the start wins over the end.
    pub(crate) fn moved(&self, whole: [f32; 2]) -> [f32; 2] {
        let (before, after) = (self.pair(BEFORE, whole), self.pair(AFTER, whole));
        [0, 1].map(|axis| known(before[axis], known(-after[axis], 0.0)))
    }

    /// Whether a box in this parent takes all the room there is on an axis across the flow.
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
            Side::LeastWidth,
            Side::MostHeight,
            Side::Left,
            Side::Bottom,
            Side::Basis,
        ];
        for (at, side) in sides.into_iter().enumerate() {
            let length = match at % 3 {
                0 => Length::Points(at as f32 - 2.0),
                1 => Length::Part(0.25 * at as f32),
                _ => Length::Auto,
            };
            style.set(side, Length::Points(7.0));
            style.set(side, length);
            assert_eq!(style.length(side), length, "{side:?}");
        }
        assert_eq!(style.length(Side::Top), Length::Auto);
        style.set(Side::Basis, Length::Auto);
        assert_eq!(style.length(Side::Basis), Length::Auto);
        assert_eq!(style.length(Side::Left), Length::Part(1.0));
    }

    #[test]
    fn a_part_of_what_is_not_known_is_not_known() {
        let mut style = Style::default();
        style.set(Side::Width, Length::Part(0.5));
        assert_eq!(style.points(SIZE, 30.0), 15.0);
        assert!(style.points(SIZE, f32::NAN).is_nan());
        assert!(style.points(SIZE + 1, 30.0).is_nan());
    }

    #[test]
    fn a_style_takes_less_than_a_hundred_bytes() {
        assert!(size_of::<Style>() <= 96, "{}", size_of::<Style>());
    }
}

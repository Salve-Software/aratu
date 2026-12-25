//! The styles of a tree. What most boxes say is in a column, and the rest is apart, for those that
//! say any of it.

use crate::grid::{Grid, PixelStyle};
use crate::style::{Align, Axis, Justify, Lengths, Scrolls, Side, Style};
use crate::tree::NONE;

const SIZES: usize = 2;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Common {
    pub(crate) size: [f32; SIZES],
    pub(crate) padding: [f32; 4],
    pub(crate) gaps: [f32; 2],
    pub(crate) grow: f32,
    pub(crate) shrink: f32,
    rare: u32,
    pub(crate) size_fractions: u8,
    pub(crate) direction: Axis,
    pub(crate) reversed: bool,
    pub(crate) justify: Justify,
    pub(crate) align: Align,
    pub(crate) align_self: Option<Align>,
    pub(crate) scrolls: Scrolls,
    pub(crate) wraps: bool,
    pub(crate) absolute: bool,
    pub(crate) hidden: bool,
    pub(crate) margins: Margins,
    pub(crate) may_cover: bool,
}

// Which margins are automatic, a bit for each side from the left, and whether there is any at all.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Margins(u8);

impl Margins {
    const SOME: u8 = 1 << 4;

    fn of(style: &Style) -> Self {
        let first = Side::MarginLeft as usize;
        if style.lengths.given >> first == 0 {
            return Self::default();
        }
        let margins = style.lengths.values[first..].iter().enumerate();
        let marks = margins.map(|(side, margin)| u8::from(margin.is_nan()) << side);
        Self(marks.fold(Self::SOME, |all, mark| all | mark))
    }

    pub(crate) fn are_given(self) -> bool {
        self.0 != 0
    }

    // Before and after the box, along an axis.
    pub(crate) fn are_auto(self, axis: usize) -> [bool; 2] {
        [self.0 & 1 << axis != 0, self.0 & 4 << axis != 0]
    }

    pub(crate) fn count_auto(self, axis: usize) -> u32 {
        (self.0 & 5 << axis).count_ones()
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rare {
    pub(crate) lengths: [f32; Style::LENGTHS - SIZES],
    pub(crate) fractions: u16,
    pub(crate) given: u16,
    pub(crate) ratio: f32,
    pub(crate) max_content: bool,
}

impl Common {
    pub(crate) fn of(style: &Style, rare: u32) -> Self {
        let [width, height, ..] = style.lengths.values;
        Self {
            size: [width, height],
            padding: style.padding,
            gaps: style.gaps,
            grow: style.grow,
            shrink: style.shrink,
            rare,
            size_fractions: style.lengths.fractions as u8 & 0b11,
            direction: style.direction,
            reversed: style.reversed,
            justify: style.justify,
            align: style.align,
            align_self: style.align_self,
            scrolls: style.scrolls,
            wraps: style.wraps,
            absolute: style.absolute,
            hidden: style.hidden,
            margins: Margins::of(style),
            may_cover: style.may_cover(),
        }
    }

    pub(crate) fn in_flow(&self) -> bool {
        !self.absolute && !self.hidden
    }

    pub(crate) fn is_sized(&self, axis: usize) -> bool {
        !self.size[axis].is_nan()
    }

    pub(crate) fn stretches(&self, parent: &Self, axis: usize) -> bool {
        let align = self.align_self.unwrap_or(parent.align);
        let is_held = self.margins.count_auto(axis) == 0;
        align == Align::Stretch && is_held && !self.is_sized(axis)
    }
}

impl Rare {
    fn of(style: &Style) -> Self {
        let [_, _, lengths @ ..] = style.lengths.values;
        Self {
            lengths,
            fractions: style.lengths.fractions >> SIZES,
            given: style.lengths.given,
            ratio: style.ratio,
            max_content: style.max_content,
        }
    }
}

#[derive(Default)]
pub(crate) struct Styles {
    common: Vec<Common>,
    rare: Vec<Rare>,
    vacant: Vec<u32>,
    pub(crate) grid: Grid,
    pub(crate) has_ratios: bool,
}

impl Styles {
    pub(crate) fn insert(&mut self, node: usize, style: &Style) {
        if node < self.common.len() {
            return self.set(node, style);
        }
        self.reach(node);
        let rare = self.keep_rare(NONE, style);
        self.common.push(Common::of(style, rare));
    }

    pub(crate) fn reserve(&mut self, nodes: usize) {
        self.common.reserve(nodes);
    }

    pub(crate) fn reach(&mut self, len: usize) {
        if len > self.common.len() {
            let plain = Common::of(&Style::DEFAULT, NONE);
            self.common.resize(len, plain);
        }
    }

    pub(crate) fn copy(&mut self, node: usize, common: Common, rare: Option<Rare>) {
        let before = self.common[node].rare;
        let rare = if let Some(rare) = rare {
            self.keep(before, rare)
        } else {
            self.vacate(before);
            NONE
        };
        self.common[node] = Common { rare, ..common };
    }

    pub(crate) fn set(&mut self, node: usize, style: &Style) {
        let rare = self.keep_rare(self.common[node].rare, style);
        self.common[node] = Common::of(style, rare);
    }

    fn keep_rare(&mut self, before: u32, style: &Style) -> u32 {
        if style.has_rare_lengths() || style.ratio != 0.0 || style.max_content {
            return self.keep(before, Rare::of(style));
        }
        self.vacate(before);
        NONE
    }

    fn keep(&mut self, before: u32, rare: Rare) -> u32 {
        self.has_ratios |= rare.ratio > 0.0;
        let place = if before == NONE {
            self.vacant.pop()
        } else {
            Some(before)
        };
        if let Some(place) = place {
            self.rare[place as usize] = rare;
            return place;
        }
        self.rare.push(rare);
        self.rare.len() as u32 - 1
    }

    fn vacate(&mut self, rare: u32) {
        if rare != NONE {
            self.vacant.push(rare);
        }
    }

    pub(crate) fn clear(&mut self, node: usize) {
        let rare = std::mem::replace(&mut self.common[node].rare, NONE);
        self.vacate(rare);
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.common.truncate(len);
        self.common.shrink_to_fit();
        self.vacant.sort_unstable();
        while (self.vacant.last()).is_some_and(|last| *last as usize + 1 == self.rare.len()) {
            self.vacant.pop();
            self.rare.pop();
        }
        self.vacant.shrink_to_fit();
        self.rare.shrink_to_fit();
    }

    pub(crate) fn common(&self, node: usize) -> &Common {
        &self.common[node]
    }

    pub(crate) fn of(&self, node: usize) -> PixelStyle<'_> {
        PixelStyle::new(&self.common[node], self)
    }

    pub(crate) fn is_flexible(&self, node: usize) -> bool {
        let common = self.common(node);
        let has_basis = |rare: &Rare| !rare.lengths[Side::Basis as usize - SIZES].is_nan();
        common.grow > 0.0 || common.shrink > 0.0 || self.rare_of(common).is_some_and(has_basis)
    }

    // Whether a node says a length as a fraction, or a ratio.
    pub(crate) fn has_parts(&self, node: usize) -> bool {
        let common = self.common(node);
        let is_part = |rare: &Rare| rare.fractions != 0 || rare.ratio > 0.0;
        common.size_fractions != 0 || self.rare_of(common).is_some_and(is_part)
    }

    pub(crate) fn has_most(&self, node: usize) -> bool {
        let rare = self.rare_of(self.common(node));
        rare.is_some_and(|rare| {
            let most =
                &rare.lengths[Side::MaxWidth as usize - SIZES..=Side::MaxHeight as usize - SIZES];
            most.iter().any(|side| !side.is_nan())
        })
    }

    pub(crate) fn rare_of(&self, common: &Common) -> Option<&Rare> {
        if common.rare == NONE {
            return None;
        }
        self.rare.get(common.rare as usize)
    }

    pub(crate) fn get(&self, node: usize) -> Style {
        let common = &self.common[node];
        let rare = self.rare_of(common);
        let mut lengths = Lengths::UNSET;
        lengths.values[..SIZES].copy_from_slice(&common.size);
        lengths.fractions = common.size_fractions.into();
        if let Some(rare) = rare {
            lengths.values[SIZES..].copy_from_slice(&rare.lengths);
            lengths.fractions |= rare.fractions << SIZES;
            lengths.given = rare.given;
        }
        Style {
            lengths,
            ratio: rare.map_or(0.0, |rare| rare.ratio),
            max_content: rare.is_some_and(|rare| rare.max_content),
            padding: common.padding,
            gaps: common.gaps,
            grow: common.grow,
            shrink: common.shrink,
            direction: common.direction,
            reversed: common.reversed,
            justify: common.justify,
            align: common.align,
            align_self: common.align_self,
            scrolls: common.scrolls,
            wraps: common.wraps,
            absolute: common.absolute,
            hidden: common.hidden,
        }
    }

    pub(crate) fn bytes(&self) -> usize {
        self.common.capacity() * size_of::<Common>()
            + self.rare.capacity() * size_of::<Rare>()
            + self.vacant.capacity() * size_of::<u32>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Length, Side};

    #[test]
    fn a_box_with_a_size_takes_little_more_than_half_of_a_style() {
        assert!(size_of::<Common>() <= 56, "{}", size_of::<Common>());
    }

    #[test]
    fn a_style_comes_back_as_it_was_set() {
        let mut styles = Styles::default();
        styles.insert(1, &Style::default());
        let mut style = Style::new(Axis::Vertical);
        style.set(Side::Height, Length::Fraction(0.5));
        (style.grow, style.align_self) = (2.0, Some(Align::End));
        styles.set(0, &style);
        assert_eq!(styles.get(0), style);
        assert!(styles.rare.is_empty());
        style.set(Side::MaxWidth, Length::Points(7.0));
        style.set(Side::Basis, Length::Fraction(0.25));
        style.ratio = 1.5;
        styles.set(0, &style);
        assert_eq!(styles.get(0), style);
        assert_eq!(styles.get(1), Style::default());

        let mut changed = styles.get(0);
        changed.set(Side::Width, Length::Points(3.0));
        styles.set(0, &changed);
        style.set(Side::Width, Length::Points(3.0));
        assert_eq!(styles.get(0), style);
    }

    #[test]
    fn what_few_boxes_say_is_given_back_with_them() {
        let mut styles = Styles::default();
        styles.insert(19, &Style::default());
        let mut style = Style::default();
        style.set(Side::Left, Length::Points(1.0));
        for _ in 0..3 {
            (0..20).for_each(|node| styles.set(node, &style));
            assert_eq!(styles.rare.len(), 20);
            (5..15).for_each(|node| styles.set(node, &Style::default()));
            (15..20).for_each(|node| styles.clear(node));
            assert_eq!(styles.vacant.len(), 15);
        }
        styles.truncate(15);
        assert_eq!((styles.rare.len(), styles.vacant.len()), (5, 0));
        assert_eq!(styles.get(4), style);
    }
}

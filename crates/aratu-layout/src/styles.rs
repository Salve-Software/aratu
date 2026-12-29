//! The styles of a tree. What most boxes say is in a column, and the rest is apart, for those that
//! say any of it. A padding or a gap that is a fraction is in points in the column, for what it was
//! last of.

use std::cell::Cell;
use std::collections::BTreeMap;

use crate::grid::{Grid, PixelStyle};
use crate::said_spaces::Said;
use crate::style::{Align, Axis, Joins, Justify, Lengths, Scrolls, Shrink, Side, Style};
use crate::tree::NONE;

const SIZES: usize = 2;

#[derive(Clone, Debug)]
pub(crate) struct Common {
    pub(crate) size: [f32; SIZES],
    pub(crate) padding: Cell<[f32; 4]>,
    pub(crate) gaps: Cell<[f32; 2]>,
    pub(crate) grow: f32,
    pub(crate) shrink: Shrink,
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
    pub(crate) stacking: Stacking,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Stacking(u8);

impl Stacking {
    const COVERS: u8 = 1;
    const IS_RELATIVE: u8 = 1 << 1;
    const KEEPS_PADDING: u8 = 1 << 2;
    const BORROWS_PADDING: u8 = 1 << 3;
    const BEGINS_WITH_ROW: u8 = 1 << 4;
    const ENDS_IN_ROW: u8 = 1 << 5;
    const ROWS: u8 = Self::BEGINS_WITH_ROW | Self::ENDS_IN_ROW;

    fn of(style: &Style) -> Self {
        let covers = u8::from(style.may_cover()) * Self::COVERS;
        let relative = u8::from(style.relative) * Self::IS_RELATIVE;
        Self(covers | relative)
    }

    pub(crate) fn may_cover(self) -> bool {
        self.0 & Self::COVERS != 0
    }

    pub(crate) fn is_relative(self) -> bool {
        self.0 & Self::IS_RELATIVE != 0
    }

    pub(crate) fn keeps_padding(self) -> bool {
        self.0 & Self::KEEPS_PADDING != 0
    }

    pub(crate) fn borrows_padding(self) -> bool {
        self.0 & Self::BORROWS_PADDING != 0
    }

    pub(crate) fn begins_with_row(self) -> bool {
        self.0 & Self::BEGINS_WITH_ROW != 0
    }

    pub(crate) fn ends_in_row(self) -> bool {
        self.0 & Self::ENDS_IN_ROW != 0
    }
}

// What a node covers of the column around it, in the bits that `Margins` and `Stacking` have for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Lies {
    margins: u8,
    rows: u8,
}

impl Lies {
    pub(crate) fn covers_sides(self) -> bool {
        self.margins & Margins::SIDES != 0
    }

    pub(crate) fn of_all(first: Self, last: Self, has_rows: bool) -> Self {
        let sides = u8::from(has_rows) * Margins::SIDES;
        Self {
            margins: first.margins & Margins::ABOVE | sides | last.margins & Margins::BELOW,
            rows: first.rows & Stacking::BEGINS_WITH_ROW | last.rows & Stacking::ENDS_IN_ROW,
        }
    }
}

impl From<Joins> for Lies {
    fn from(joins: Joins) -> Self {
        let (margins, rows) = match joins {
            Joins::Nothing => (0, 0),
            Joins::Neighbors => (Margins::ABOVE | Margins::BELOW, 0),
            Joins::Edges => (Margins::LIES, Stacking::ROWS),
        };
        Self { margins, rows }
    }
}

impl From<Lies> for Joins {
    fn from(lies: Lies) -> Self {
        match (lies.covers_sides(), lies.margins) {
            (true, _) => Self::Edges,
            (false, 0) => Self::Nothing,
            (false, _) => Self::Neighbors,
        }
    }
}

// Which margins are automatic, a bit for each side from the left, whether a style says any, and what is
// covered of the column around it, which counts as margins below zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Margins(u8);

impl Margins {
    const SOME: u8 = 1 << 4;
    const ABOVE: u8 = 1 << 5;
    const SIDES: u8 = 1 << 6;
    const BELOW: u8 = 1 << 7;
    const LIES: u8 = Self::ABOVE | Self::SIDES | Self::BELOW;

    fn of(style: &Style) -> Self {
        let first = Side::MarginLeft as usize;
        if style.lengths.given & 0b1111 << first == 0 {
            return Self::default();
        }
        let margins = style.lengths.values[first..].iter().enumerate();
        let marks = margins.map(|(side, margin)| u8::from(margin.is_nan()) << side);
        Self(marks.fold(Self::SOME, |all, mark| all | mark))
    }

    fn lying(self, lies: Lies) -> Self {
        Self(self.0 & !Self::LIES | lies.margins)
    }

    pub(crate) fn are_given(self) -> bool {
        self.0 != 0
    }

    pub(crate) fn are_said(self) -> bool {
        self.0 & Self::SOME != 0
    }

    pub(crate) fn cover_any(self) -> bool {
        self.0 & Self::LIES != 0
    }

    pub(crate) fn cover_above(self) -> bool {
        self.0 & Self::ABOVE != 0
    }

    pub(crate) fn cover_sides(self) -> bool {
        self.0 & Self::SIDES != 0
    }

    pub(crate) fn cover_below(self) -> bool {
        self.0 & Self::BELOW != 0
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
    #[inline]
    pub(crate) fn of(style: &Style, rare: u32) -> Self {
        let [width, height, ..] = style.lengths.values;
        Self {
            size: [width, height],
            padding: Cell::new(style.spaces.padding),
            gaps: Cell::new(style.spaces.gaps),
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
            stacking: Stacking::of(style),
        }
    }

    pub(crate) fn in_flow(&self) -> bool {
        !self.absolute && !self.hidden
    }

    pub(crate) fn is_sized(&self, axis: usize) -> bool {
        !self.size[axis].is_nan()
    }

    pub(crate) fn has_height_fraction(&self) -> bool {
        self.size_fractions & 1 << Axis::Vertical as u8 != 0
    }

    pub(crate) fn keeps_height_in_column(&self) -> bool {
        let scrolls = self.scrolls.goes_along(Axis::Vertical);
        let is_stiff = |factor| factor == 0.0;
        self.shrink.factor().map_or(!scrolls, is_stiff)
    }

    pub(crate) fn stretches(&self, parent: &Self, axis: usize) -> bool {
        let align = self.align_self.unwrap_or(parent.align);
        let is_held = self.margins.count_auto(axis) == 0;
        align == Align::Stretch && is_held && !self.is_sized(axis)
    }
}

impl Rare {
    const ANY_PADDING: u16 = 1 << (Style::LENGTHS - SIZES);
    const ANY_GAP: u16 = Self::ANY_PADDING << 1;
    const PARTS_OF_HEIGHT: u16 = (1 << Side::MinHeight as u16
        | 1 << Side::MaxHeight as u16
        | 1 << Side::Top as u16
        | 1 << Side::Bottom as u16
        | 1 << Side::Basis as u16)
        >> SIZES;

    fn of(style: &Style) -> Self {
        let [_, _, lengths @ ..] = style.lengths.values;
        let spaces = style.space_fractions;
        let padding = u16::from(spaces.has_padding()) * Self::ANY_PADDING;
        let gaps = u16::from(spaces.has_gaps()) * Self::ANY_GAP;
        Self {
            lengths,
            fractions: style.lengths.fractions >> SIZES | padding | gaps,
            given: style.lengths.given,
            ratio: style.ratio,
            max_content: style.max_content,
        }
    }

    pub(crate) fn says_any(&self, first: Side, last: Side) -> bool {
        let sides = (2 << (last as u16 - first as u16)) - 1;
        self.given >> first as u16 & sides != 0
    }

    pub(crate) fn has_padding_fractions(&self) -> bool {
        self.fractions & Self::ANY_PADDING != 0
    }

    pub(crate) fn has_gap_fractions(&self) -> bool {
        self.fractions & Self::ANY_GAP != 0
    }

    // Of what is around it, if that is a column.
    pub(crate) fn has_parts_of_height(&self) -> bool {
        self.fractions & Self::PARTS_OF_HEIGHT != 0
    }
}

#[derive(Default)]
pub(crate) struct Styles {
    common: Vec<Common>,
    rare: Vec<Rare>,
    vacant: Vec<u32>,
    pub(crate) said_spaces: BTreeMap<usize, Said>,
    pub(crate) grid: Grid,
    pub(crate) may_mind_height: bool,
    pub(crate) has_parts_to_note: bool,
}

impl Styles {
    pub(crate) fn insert(&mut self, node: usize, style: &Style) {
        if node < self.common.len() {
            return self.write(node, style);
        }
        self.reach(node);
        if style.has_rare() {
            let rare = self.keep(NONE, Rare::of(style));
            self.common.push(Common::of(style, rare));
            return self.keep_said_spaces(node, style);
        }
        self.common.push(Common::of(style, NONE));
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
        let lies = self.lies(node);
        let before = &self.common[node];
        let (stacking, lent) = (before.stacking, before.padding.get());
        self.write(node, style);
        self.lie(node, lies);
        self.common[node].stacking.0 |= stacking.0 & Stacking::KEEPS_PADDING;
        if stacking.borrows_padding() && self.has_no_padding(node) {
            self.borrow_padding(node, true);
            if !style.absolute {
                self.common[node].padding.set(lent);
            }
        }
    }

    fn write(&mut self, node: usize, style: &Style) {
        let before = self.common[node].rare;
        if style.has_rare() {
            let rare = self.keep(before, Rare::of(style));
            self.common[node] = Common::of(style, rare);
            return self.keep_said_spaces(node, style);
        }
        self.vacate(before);
        self.common[node] = Common::of(style, NONE);
    }

    pub(crate) fn hide(&mut self, node: usize, is_hidden: bool) {
        self.common[node].hidden = is_hidden;
    }

    pub(crate) fn keep_padding(&mut self, node: usize) {
        self.common[node].stacking.0 |= Stacking::KEEPS_PADDING;
    }

    pub(crate) fn lie(&mut self, node: usize, lies: Lies) {
        let common = &mut self.common[node];
        common.margins = common.margins.lying(lies);
        common.stacking.0 = common.stacking.0 & !Stacking::ROWS | lies.rows;
    }

    pub(crate) fn lies(&self, node: usize) -> Lies {
        let Common {
            margins, stacking, ..
        } = &self.common[node];
        Lies {
            margins: margins.0 & Margins::LIES,
            rows: stacking.0 & Stacking::ROWS,
        }
    }

    pub(crate) fn borrow_padding(&mut self, node: usize, borrows: bool) -> bool {
        let common = &mut self.common[node];
        let is_new = common.stacking.borrows_padding() != borrows;
        if is_new {
            common.stacking.0 ^= Stacking::BORROWS_PADDING;
            common.padding.set([0.0; 4]);
        }
        is_new
    }

    pub(crate) fn borrows_padding(&self, node: usize) -> bool {
        self.common[node].stacking.borrows_padding()
    }

    fn has_no_padding(&self, node: usize) -> bool {
        let common = &self.common[node];
        let has_fractions = (self.rare_of(common)).is_some_and(Rare::has_padding_fractions);
        common.stacking.borrows_padding() || common.padding.get() == [0.0; 4] && !has_fractions
    }

    pub(crate) fn is_plain_column(&self, node: usize) -> bool {
        let common = &self.common[node];
        self.of(node).may_be_covered()
            && common.scrolls == Scrolls::Nowhere
            && self.has_no_padding(node)
            && !common.is_sized(0)
    }

    fn keep(&mut self, before: u32, rare: Rare) -> u32 {
        self.may_mind_height |= rare.ratio > 0.0;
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
        self.said_spaces.split_off(&len);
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
            lengths.fractions |= (rare.fractions & (Rare::ANY_PADDING - 1)) << SIZES;
            lengths.given = rare.given;
        }
        let (spaces, space_fractions) = self.spaces_as_said(node);
        Style {
            lengths,
            ratio: rare.map_or(0.0, |rare| rare.ratio),
            max_content: rare.is_some_and(|rare| rare.max_content),
            spaces,
            space_fractions,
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
            relative: common.stacking.is_relative(),
            hidden: common.hidden,
        }
    }

    pub(crate) fn bytes(&self) -> usize {
        self.common.capacity() * size_of::<Common>()
            + self.rare.capacity() * size_of::<Rare>()
            + self.vacant.capacity() * size_of::<u32>()
            + self.said_spaces.len() * size_of::<(usize, Said)>()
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

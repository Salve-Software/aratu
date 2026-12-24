//! The styles of a tree. What most boxes say is in a column, and the rest is apart, for those that
//! say any of it.

use crate::grid::{Grid, PixelStyle};
use crate::style::{Align, Axis, Justify, Lengths, Style};

pub(crate) const NONE: u32 = 0;

const SIZES: usize = 2;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Common {
    pub(crate) size: [f32; SIZES],
    pub(crate) padding: [f32; 4],
    pub(crate) gap: f32,
    pub(crate) grow: f32,
    pub(crate) shrink: f32,
    rare: u32,
    pub(crate) size_fractions: u8,
    pub(crate) direction: Axis,
    pub(crate) justify: Justify,
    pub(crate) align: Align,
    pub(crate) align_self: Option<Align>,
    pub(crate) scrolls: Option<Axis>,
    pub(crate) wraps: bool,
    pub(crate) absolute: bool,
    pub(crate) hidden: bool,
    pub(crate) margin_auto: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rare {
    pub(crate) lengths: [f32; Style::LENGTHS - SIZES],
    pub(crate) fractions: u16,
    given: u16,
    pub(crate) ratio: f32,
}

impl Common {
    pub(crate) const PLAIN: Self = Self::of(&Style::DEFAULT, NONE);

    pub(crate) const fn of(style: &Style, rare: u32) -> Self {
        let [width, height, ..] = style.lengths.values;
        Self {
            size: [width, height],
            padding: style.padding,
            gap: style.gap,
            grow: style.grow,
            shrink: style.shrink,
            rare,
            size_fractions: style.lengths.fractions as u8 & 0b11,
            direction: style.direction,
            justify: style.justify,
            align: style.align,
            align_self: style.align_self,
            scrolls: style.scrolls,
            wraps: style.wraps,
            absolute: style.absolute,
            hidden: style.hidden,
            margin_auto: style.margin_auto,
        }
    }

    pub(crate) fn is_plain(&self) -> bool {
        self.rare == NONE
    }

    pub(crate) fn in_flow(&self) -> bool {
        !self.absolute && !self.hidden
    }

    pub(crate) fn is_sized(&self, axis: usize) -> bool {
        !self.size[axis].is_nan()
    }

    pub(crate) fn stretches(&self, parent: &Self, axis: usize) -> bool {
        let align = self.align_self.unwrap_or(parent.align);
        align == Align::Stretch && !self.margin_auto && !self.is_sized(axis)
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
        }
    }
}

// The first of the rare parts is that of all who say nothing of it.
pub(crate) struct Styles {
    common: Vec<Common>,
    rare: Vec<Rare>,
    vacant: Vec<u32>,
    pub(crate) grid: Grid,
}

impl Default for Styles {
    fn default() -> Self {
        Self {
            common: Vec::new(),
            rare: vec![Rare::of(&Style::DEFAULT)],
            vacant: Vec::new(),
            grid: Grid::default(),
        }
    }
}

impl Styles {
    pub(crate) fn make_room(&mut self, len: usize) {
        self.common.resize(len, Common::PLAIN);
    }

    pub(crate) fn set(&mut self, node: usize, style: &Style) {
        let before = self.common[node].rare;
        let rare = if style.has_rare_lengths() || style.ratio != 0.0 {
            self.keep(before, Rare::of(style))
        } else {
            self.vacate(before);
            NONE
        };
        self.common[node] = Common::of(style, rare);
    }

    fn keep(&mut self, before: u32, rare: Rare) -> u32 {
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

    pub(crate) fn rare_of(&self, common: &Common) -> &Rare {
        &self.rare[common.rare as usize]
    }

    pub(crate) fn get(&self, node: usize) -> Style {
        let common = &self.common[node];
        let rare = self.rare_of(common);
        let mut lengths = Lengths {
            fractions: u16::from(common.size_fractions) | rare.fractions << SIZES,
            given: rare.given,
            ..Lengths::AUTO
        };
        let (size, others) = lengths.values.split_at_mut(SIZES);
        size.copy_from_slice(&common.size);
        others.copy_from_slice(&rare.lengths);
        Style {
            lengths,
            ratio: rare.ratio,
            padding: common.padding,
            gap: common.gap,
            grow: common.grow,
            shrink: common.shrink,
            direction: common.direction,
            justify: common.justify,
            align: common.align,
            align_self: common.align_self,
            scrolls: common.scrolls,
            wraps: common.wraps,
            absolute: common.absolute,
            hidden: common.hidden,
            margin_auto: common.margin_auto,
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
        styles.make_room(2);
        let mut style = Style::new(Axis::Vertical);
        style.set(Side::Height, Length::Fraction(0.5));
        (style.grow, style.align_self) = (2.0, Some(Align::End));
        styles.set(0, &style);
        assert_eq!(styles.get(0), style);
        assert_eq!(styles.rare.len(), 1);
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
        styles.make_room(20);
        let mut style = Style::default();
        style.set(Side::Left, Length::Points(1.0));
        for _ in 0..3 {
            (0..20).for_each(|node| styles.set(node, &style));
            assert_eq!(styles.rare.len(), 21);
            (5..15).for_each(|node| styles.set(node, &Style::default()));
            (15..20).for_each(|node| styles.clear(node));
            assert_eq!(styles.vacant.len(), 15);
        }
        styles.truncate(15);
        assert_eq!((styles.rare.len(), styles.vacant.len()), (6, 0));
        assert_eq!(styles.get(4), style);
    }
}

//! Flex lines: the items of each one, and how they grow and shrink.

use std::ops::Range;

use super::placing::Inside;
use super::{AvailableWidth, Flow, HORIZONTAL, VERTICAL, clamp_size};
use crate::grid::PixelStyle;
use crate::style::{Align, Axis, Justify, or_if_nan};
use crate::styles::Margins;
use crate::tree::{Marks, NONE, slot};

// Whole pixels add up exactly; the shares of a line do not.
pub(super) const EPSILON: f32 = 1.0 / 1024.0;

#[derive(Clone, Copy)]
pub(crate) struct Item {
    pub(super) node: u32,
    pub(super) align: Align,
    pub(super) stretched: bool,
    pub(super) margins: Margins,
    pub(super) definite: bool,
    pub(super) by_ratio: bool,
    pub(super) is_moved: bool,
    frozen: bool,
    factor: f32,
    pads: f32,
    base: f32,
    pub(super) main: f32,
    pub(super) main_margins: f32,
    pub(super) cross_margins: f32,
    pub(super) least: f32,
    most: f32,
    excess: f32,
    pub(super) cross: f32,
    pub(super) cross_least: f32,
    pub(super) cross_most: f32,
    pub(super) rise: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Line {
    pub(super) end: usize,
    pub(super) cross: f32,
    pub(super) rise: f32,
}

impl Item {
    fn is_by_baseline(&self) -> bool {
        self.align == Align::Baseline && self.margins.count_auto(VERTICAL) == 0
    }

    pub(super) fn outer_main(&self) -> f32 {
        self.main + self.main_margins
    }

    fn outer_cross(&self) -> f32 {
        self.cross + self.cross_margins
    }

    // What a row covers is below zero on each side, so a sum of zero is made of nothing.
    pub(super) fn has_room_around(&self) -> bool {
        let sums = [self.main_margins, self.cross_margins];
        self.margins.are_said() || sums != [0.0; 2]
    }

    pub(super) fn room_before_aside_and_after(
        &self,
        margins: [f32; 4],
        main: usize,
        [share, left]: [f32; 2],
        aside: f32,
    ) -> [f32; 3] {
        let cross = 1 - main;
        let aside = match self.margins.are_auto(cross) {
            [true, true] => left.max(0.0) / 2.0,
            [true, false] => left.max(0.0),
            [false, true] => 0.0,
            [false, false] => aside,
        };
        let shares = self.margins.are_auto(main);
        let [before, after] = shares.map(|is_auto| if is_auto { share } else { 0.0 });
        let [before, after] = [before + margins[main], after + margins[main + 2]];
        [before, aside + margins[cross], after]
    }
}

pub(super) fn total_gap(items: usize, gap: f32) -> f32 {
    gap * items.saturating_sub(1) as f32
}

#[cfg(test)]
thread_local! {
    pub(crate) static ITEMS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Flow<'_> {
    pub(super) fn push_flow_items(
        &mut self,
        node: usize,
        inside: [f32; 2],
        definite: bool,
    ) -> Inside {
        let style = self.style(node);
        let whole = [inside[0], if definite { inside[1] } else { f32::NAN }];
        let mut found = Inside::default();
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let asks = self.style(child);
            if asks.in_flow() {
                let item = if asks.margins.are_given() {
                    self.item_with_margins(child, style, inside, whole)
                } else {
                    self.item::<false>(child, style, inside, whole)
                };
                #[cfg(test)]
                ITEMS.set(ITEMS.get() + 1);
                self.items.push(item);
                found.minds_height |= asks.may_follow_height_around();
                found.minds_if_known |= asks.has_basis();
            } else {
                found.has_others = true;
            }
        }
        found.minds_if_known |= style.wraps;
        found.minds_if_known &= style.direction == Axis::Vertical;
        found
    }

    pub(super) fn is_any_wide_by_height(&self, from: usize) -> bool {
        let looks = |item: &Item| self.nodes[item.node as usize].looks;
        self.may_mind_height() && self.items[from..].iter().any(looks)
    }

    fn may_mind_height(&self) -> bool {
        self.styles.may_mind_height || !self.rules.is_empty()
    }

    pub(super) fn minds_own_height(&self, node: usize, first_item: usize) -> bool {
        self.may_mind_height()
            && (self.is_any_wide_by_height(first_item) || self.styles.has_gap_fractions(node))
    }

    #[inline(never)]
    fn item_with_margins(
        &mut self,
        child: usize,
        style: PixelStyle<'_>,
        inside: [f32; 2],
        whole: [f32; 2],
    ) -> Item {
        self.item::<true>(child, style, inside, whole)
    }

    fn item<const HAS_MARGINS: bool>(
        &mut self,
        child: usize,
        style: PixelStyle<'_>,
        inside: [f32; 2],
        whole: [f32; 2],
    ) -> Item {
        match style.direction {
            Axis::Horizontal => self.row_item::<HAS_MARGINS>(child, style, inside, whole),
            Axis::Vertical => self.column_item::<HAS_MARGINS>(child, style, inside, whole),
        }
    }

    fn row_item<const HAS_MARGINS: bool>(
        &mut self,
        child: usize,
        style: PixelStyle<'_>,
        inside: [f32; 2],
        whole: [f32; 2],
    ) -> Item {
        let mut margins = [0.0; 2];
        if HAS_MARGINS {
            margins = self.margin_size_of_item(child, style, inside[0]);
        }
        let asks = self.style(child);
        let pads = asks.padding_size();
        let inside = [inside[0] - margins[0], inside[1] - margins[1]];
        let [across, down] = asks.apply_ratio(asks.size(whole));
        let limits = [asks.least(whole), asks.most(whole)];
        let (least, most) = (asks.apply_ratio(limits[0]), asks.apply_ratio(limits[1]));
        let stretched = asks.stretches(&style, VERTICAL);
        let mut tall = clamp_size(down, least[1], most[1]).max(pads[1]);
        if stretched && !style.wraps {
            tall = clamp_size(whole[1] - margins[1], least[1], most[1]).max(pads[1]);
            tall = if whole[1].is_nan() { f32::NAN } else { tall };
        } else if down.is_nan() {
            tall = f32::NAN;
        }
        let basis = asks.basis(whole[0]);
        let mut base = or_if_nan(basis, across);
        if base.is_nan() && asks.ratio() > 0.0 {
            base = asks.width_by_ratio(tall);
        }
        if base.is_nan() {
            base = self.content_width(child, AvailableWidth::MaxContent, tall);
        }
        let base = base.max(pads[0]);
        let mut floor = limits[0][0];
        if floor.is_nan() && asks.scrolls.goes_along(Axis::Horizontal) {
            floor = 0.0;
        }
        if floor.is_nan() && !basis.is_nan() {
            floor = self.min_content_width(child, across, most[0], tall);
        }
        let main = clamp_size(base, or_if_nan(floor, least[0]).max(least[0]), most[0]).max(pads[0]);
        let is_by_ratio = asks.ratio() > 0.0 && !asks.is_sized(VERTICAL);
        Item {
            node: child as u32,
            align: asks.align_self.unwrap_or(style.align),
            stretched,
            margins: asks.margins,
            definite: stretched || !down.is_nan(),
            by_ratio: is_by_ratio,
            is_moved: asks.has_insets(),
            frozen: false,
            factor: asks.grow,
            pads: pads[0],
            base,
            main,
            main_margins: margins[0],
            cross_margins: margins[1],
            least: floor.max(if floor.is_nan() { f32::NAN } else { pads[0] }),
            most: limits[1][0],
            excess: 0.0,
            cross: match (stretched && !style.wraps, is_by_ratio) {
                (true, _) => clamp_size(inside[1], limits[0][1], limits[1][1]),
                (_, true) => f32::NAN,
                _ => tall,
            },
            cross_least: limits[0][1].max(pads[1]),
            cross_most: limits[1][1],
            rise: 0.0,
        }
    }

    fn min_content_width(&mut self, child: usize, across: f32, most: f32, tall: f32) -> f32 {
        let least = self.content_width(child, AvailableWidth::MinContent, tall);
        least.min(across).min(most)
    }

    fn column_item<const HAS_MARGINS: bool>(
        &mut self,
        child: usize,
        style: PixelStyle<'_>,
        inside: [f32; 2],
        whole: [f32; 2],
    ) -> Item {
        let mut margins = [0.0; 2];
        if HAS_MARGINS {
            margins = self.margin_size_of_item(child, style, inside[0]);
        }
        let asks = self.style(child);
        let pads = asks.padding_size();
        let inside = [inside[0] - margins[0], inside[1] - margins[1]];
        let [across, down] = asks.apply_ratio(asks.size(whole));
        let limits = [asks.least(whole), asks.most(whole)];
        let (least, most) = (asks.apply_ratio(limits[0]), asks.apply_ratio(limits[1]));
        let stretched = asks.stretches(&style, HORIZONTAL);
        let wide = match (stretched && !style.wraps, across.is_nan()) {
            (true, _) => clamp_size(inside[0], limits[0][0], limits[1][0]),
            (_, false) => clamp_size(across, least[0], most[0]),
            _ => {
                let room = AvailableWidth::Definite(clamp_size(inside[0], least[0], most[0]));
                let tall = clamp_size(down, least[1], most[1]);
                clamp_size(self.content_width(child, room, tall), least[0], most[0])
            }
        };
        let wide = wide.max(pads[0]);
        let basis = asks.basis(whole[1]);
        let mut base = or_if_nan(basis, down);
        if base.is_nan() && asks.ratio() > 0.0 {
            base = asks.height_by_ratio(wide);
        }
        let is_definite = !base.is_nan();
        if base.is_nan() {
            let is_rigid = asks.grow == 0.0 && asks.keeps_height_in_column();
            base = self.height_of_content(child, wide, is_rigid || inside[1].is_nan());
        }
        let mut floor = limits[0][1];
        if floor.is_nan() && asks.scrolls.goes_along(Axis::Vertical) {
            floor = 0.0;
        }
        if !basis.is_nan() {
            let (size, limits) = ([wide, down], [floor, most[1]]);
            [base, floor] = self.base_and_floor(child, style, size, base, limits, inside[1]);
        }
        let base = base.max(pads[1]);
        let main = clamp_size(base, or_if_nan(floor, least[1]).max(least[1]), most[1]).max(pads[1]);
        Item {
            node: child as u32,
            align: asks.align_self.unwrap_or(style.align),
            stretched,
            margins: asks.margins,
            definite: is_definite || !whole[1].is_nan(),
            by_ratio: asks.ratio() > 0.0 && !stretched && !asks.is_sized(HORIZONTAL),
            is_moved: asks.has_insets(),
            frozen: false,
            factor: asks.grow,
            pads: pads[1],
            base,
            main,
            main_margins: margins[1],
            cross_margins: margins[0],
            least: floor.max(if floor.is_nan() { f32::NAN } else { pads[1] }),
            most: limits[1][1],
            excess: 0.0,
            cross: wide,
            cross_least: limits[0][0].max(pads[0]),
            cross_most: limits[1][0],
            rise: 0.0,
        }
    }

    fn margin_size_of_item(
        &mut self,
        child: usize,
        around: PixelStyle<'_>,
        width: f32,
    ) -> [f32; 2] {
        let before = |at: &usize| slot(self.nodes[*at].previous);
        let mut earlier = std::iter::successors(before(&child), before);
        let before = earlier.find(|node| self.style(*node).in_flow());
        let before = before.map(|node| self.style(node));
        let asks = self.style(child);
        if asks.margins.cover_any() {
            self.note_row_above(child, around, before);
        }
        if asks.stacking.borrows_padding() {
            self.lend_padding(child, around);
        }
        let after = |at: &usize| slot(self.nodes[*at].next);
        let mut siblings = std::iter::successors(after(&child), after);
        let is_last = || !siblings.any(|next| self.style(next).in_flow());
        let before = before.map(|before| before.margins);
        let margins = self.margins_between(child, around, width, before, is_last);
        let [left, top, right, bottom] = margins;
        [left + right, top + bottom]
    }

    pub(super) fn is_under_a_row(&self, node: usize) -> bool {
        let style = self.styles.common(node);
        let still_covers = style.in_flow() && style.margins.cover_any();
        still_covers && self.nodes[node].marks.has(Marks::UNDER_A_ROW)
    }

    fn note_row_above(
        &mut self,
        child: usize,
        around: PixelStyle<'_>,
        before: Option<PixelStyle<'_>>,
    ) {
        let is_under = match before {
            Some(before) => before.stacking.ends_in_row(),
            None => {
                slot(self.nodes[child].parent).is_some_and(|parent| self.is_under_a_row(parent))
            }
        };
        let is_under = is_under && around.may_be_covered();
        if self.nodes[child].marks.has(Marks::UNDER_A_ROW) == is_under {
            return;
        }
        if is_under {
            self.nodes[child].marks.add(Marks::UNDER_A_ROW);
        } else {
            self.nodes[child].marks.take(Marks::UNDER_A_ROW);
        }
        if !self.nodes[child].fresh {
            self.forget_what_is_inside(child as u32);
        }
    }

    #[cold]
    pub(super) fn lend_padding(&mut self, child: usize, around: PixelStyle<'_>) {
        let [left, _, right, _] = if around.may_be_covered() {
            around.padding.get()
        } else {
            [0.0; 4]
        };
        let lent = [left, 0.0, right, 0.0];
        if self.styles.common(child).padding.replace(lent) != lent {
            self.forget_measures(child);
        }
    }

    pub(super) fn margins_between(
        &self,
        child: usize,
        column: PixelStyle<'_>,
        width: f32,
        before: Option<Margins>,
        is_last: impl FnOnce() -> bool,
    ) -> [f32; 4] {
        let asks = self.style(child);
        let mut margins = asks.margins(width);
        if !asks.margins.cover_any() || !column.may_be_covered() || !column.has_spaces() {
            return margins;
        }
        if asks.margins.cover_above() && before.is_some_and(Margins::cover_below) {
            margins[1] -= column.main_gap();
        }
        if !asks.margins.cover_sides() {
            return margins;
        }
        let [left, above, right, under] = column.pads();
        (margins[0], margins[2]) = (margins[0] - left, margins[2] - right);
        if !column.scrolls.goes_along(Axis::Vertical) {
            let is_first = asks.stacking.begins_with_row() && before.is_none();
            let is_last = asks.stacking.ends_in_row() && is_last();
            margins[1] -= if is_first { above } else { 0.0 };
            margins[3] -= if is_last { under } else { 0.0 };
        }
        margins
    }

    // The height that a child with a basis starts from, and the least one that it gets. They go by its
    // content only where one of them is not known.
    #[inline(never)]
    fn base_and_floor(
        &mut self,
        child: usize,
        column: PixelStyle<'_>,
        [wide, down]: [f32; 2],
        basis: f32,
        [floor, most]: [f32; 2],
        room: f32,
    ) -> [f32; 2] {
        if !floor.is_nan() && !room.is_nan() {
            return [basis, floor];
        }
        let content = if down.is_nan() {
            self.content_height(child, wide)
        } else {
            down
        };
        let floor = or_if_nan(floor, content.min(most));
        if !room.is_nan() {
            return [basis, floor];
        }
        let asks = self.style(child);
        let grown = if asks.grow == 0.0 {
            content.min(basis)
        } else {
            content
        };
        if column.shrink_of(asks) == 0.0 {
            [grown.max(basis), floor]
        } else {
            [grown, floor]
        }
    }

    pub(super) fn push_lines(&mut self, from: usize, style: PixelStyle<'_>, room: f32) -> f32 {
        let (first, to) = (self.lines.len(), self.items.len());
        let (mut start, mut taken) = (from, 0.0);
        while start < to {
            let line = self.next_line(start, to, style, room);
            self.lines.push(line);
            (start, taken) = (line.end, taken + line.cross);
        }
        taken + total_gap(self.lines.len() - first, style.cross_gap())
    }

    fn next_line(&mut self, from: usize, to: usize, style: PixelStyle<'_>, room: f32) -> Line {
        let end = self.last_that_fits(from, to, style, room);
        self.flex_items(from, end, style, room);
        let is_row = style.direction == Axis::Horizontal;
        let (mut cross, mut rise) = (0.0_f32, f32::NAN);
        for at in from..end {
            let item = self.items[at];
            if is_row && item.cross.is_nan() {
                let height = if item.by_ratio {
                    self.style(item.node as usize).height_by_ratio(item.main)
                } else {
                    self.height_of_content(item.node as usize, item.main, !item.stretched)
                };
                self.items[at].cross = clamp_size(height, item.cross_least, item.cross_most);
            }
            cross = cross.max(self.items[at].outer_cross());
        }
        if is_row && self.shares_baseline(from, end) {
            rise = 0.0;
            for at in from..end {
                let item = self.items[at];
                if item.is_by_baseline() {
                    let node = item.node as usize;
                    let above = self.style(node).margins(room)[VERTICAL];
                    let size = [item.main, item.cross];
                    let item_rise = above + self.baseline_of(node, size, item.definite);
                    self.items[at].rise = item_rise;
                    rise = rise.max(item_rise);
                }
            }
            for item in &self.items[from..end] {
                let above = if item.is_by_baseline() {
                    rise - item.rise
                } else {
                    0.0
                };
                cross = cross.max(above + item.outer_cross());
            }
        }
        Line { end, cross, rise }
    }

    fn last_that_fits(&self, from: usize, to: usize, style: PixelStyle<'_>, room: f32) -> usize {
        if !style.wraps || room.is_nan() {
            return to;
        }
        let (gap, mut taken) = (style.main_gap(), self.items[from].outer_main());
        for at in from + 1..to {
            taken += gap + self.items[at].outer_main();
            if taken > room + EPSILON && taken > room + self.slack_of(from..at + 1, style, room) {
                return at;
            }
        }
        to
    }

    // An app that works out how large items have to be for so many to fit in a line does not know of
    // the pixels that they and what is around them are rounded to.
    fn slack_of(&self, items: Range<usize>, style: PixelStyle<'_>, room: f32) -> f32 {
        let axis = style.direction as usize;
        let gaps = style.main_gap_rounded_by() * (items.len() - 1) as f32;
        let own = self.items[items].iter();
        let own = own.map(|item| {
            self.style(item.node as usize)
                .main_size_rounded_by(axis, room)
        });
        let rounded_by = own.fold(gaps, |sum, by| sum + by);
        if rounded_by > EPSILON {
            rounded_by + 1.0
        } else {
            0.0
        }
    }

    fn shares_baseline(&self, from: usize, to: usize) -> bool {
        let items = self.items[from..to].iter();
        items.filter(|item| item.is_by_baseline()).nth(1).is_some()
    }

    fn flex_items(&mut self, from: usize, to: usize, style: PixelStyle<'_>, room: f32) {
        let mut apart = total_gap(to - from, style.main_gap());
        let (mut taken, mut grow) = (0.0, 0.0);
        for item in &self.items[from..to] {
            apart += item.main_margins;
            (taken, grow) = (taken + item.main, grow + item.factor);
        }
        let room = room - apart;
        let grows = room > taken;
        if room.is_nan() || (room - taken).abs() <= EPSILON || (grows && grow == 0.0) {
            return;
        }
        if !grows && !self.may_shrink(from..to, style) {
            return;
        }
        let mut first = room;
        for at in from..to {
            let item = self.items[at];
            let is_held = if grows {
                item.base > item.main
            } else {
                item.base < item.main
            };
            let is_frozen = item.factor == 0.0 || is_held;
            if !is_frozen && item.least.is_nan() {
                self.items[at].least = self.min_main_size(at, style, grows);
            }
            self.items[at].frozen = is_frozen;
            first -= if is_frozen { item.main } else { item.base };
        }
        self.share_room(from..to, grows, room, first);
        self.round_shares(from..to);
    }

    // Has each item shrink by its factor and not grow, for the few lines that are too full.
    fn may_shrink(&mut self, items: Range<usize>, style: PixelStyle<'_>) -> bool {
        let mut shrink = 0.0;
        for at in items {
            let asks = self.style(self.items[at].node as usize);
            self.items[at].factor = style.shrink_of(asks);
            shrink += self.items[at].factor;
        }
        shrink > 0.0
    }

    fn share_room(&mut self, items: Range<usize>, grows: bool, room: f32, first: f32) {
        let Range {
            start: from,
            end: to,
        } = items;
        loop {
            let (mut free, mut factors, mut weights) = (room, 0.0, 0.0);
            for item in &self.items[from..to] {
                if item.frozen {
                    free -= item.main;
                    continue;
                }
                free -= item.base;
                factors += item.factor;
                weights += item.factor * (item.base - item.pads);
            }
            if factors == 0.0 {
                return;
            }
            if factors < 1.0 && (first * factors).abs() < free.abs() {
                free = first * factors;
            }
            let mut excess = 0.0;
            for item in self.items[from..to].iter_mut().filter(|item| !item.frozen) {
                let share = match grows {
                    true => item.factor / factors,
                    false if weights > 0.0 => item.factor * (item.base - item.pads) / weights,
                    false => 0.0,
                };
                let wanted = item.base + free * share;
                item.main = clamp_size(wanted, item.least, item.most).max(0.0);
                item.excess = item.main - wanted;
                excess += item.excess;
            }
            if excess == 0.0 {
                return;
            }
            for item in self.items[from..to].iter_mut().filter(|item| !item.frozen) {
                item.frozen = item.excess != 0.0 && (item.excess > 0.0) == (excess > 0.0);
            }
        }
    }

    // The items of a line end where they would, to the nearest pixel, so none is left over.
    fn round_shares(&mut self, items: Range<usize>) {
        let (mut end, mut start) = (0.0, 0.0);
        for item in &mut self.items[items] {
            end += item.main;
            let next = end.round();
            item.main = next - start;
            start = next;
        }
    }

    pub(super) fn min_main_size(&mut self, at: usize, style: PixelStyle<'_>, grows: bool) -> f32 {
        let item = self.items[at];
        let (child, asks) = (item.node as usize, self.style(item.node as usize));
        if grows {
            return item.pads;
        }
        let own = if asks.is_sized(style.direction as usize) {
            item.base
        } else {
            f32::NAN
        };
        let least = match style.direction {
            Axis::Horizontal => self.min_content_width(child, own, item.most, item.cross),
            Axis::Vertical => (self.least_height(child, item.cross).min(own)).min(item.most),
        };
        least.max(item.pads)
    }
}

pub(super) fn justify_offsets(
    justify: Justify,
    free: f32,
    count: usize,
    reversed: bool,
) -> (f32, f32) {
    let (open, count) = (free.max(0.0), count as f32);
    let safe_start = if reversed { free.min(0.0) } else { 0.0 };
    match justify {
        Justify::Start => (0.0, 0.0),
        Justify::Center => (free / 2.0, 0.0),
        Justify::End => (free, 0.0),
        Justify::SafeEnd => (open, 0.0),
        Justify::SpaceBetween if count < 2.0 => (safe_start, 0.0),
        Justify::SpaceBetween => (safe_start, open / (count - 1.0)),
        Justify::SpaceAround => (safe_start + open / count / 2.0, open / count),
        Justify::SpaceEvenly => (safe_start + open / (count + 1.0), open / (count + 1.0)),
    }
}

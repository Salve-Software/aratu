//! Children gathered into lines, which stretch and shrink into the room there is.

use super::{ACROSS, Contents, DOWN, Flow, Room, limit};
use crate::style::{Align, Axis, BASIS, Justify, LEAST, MOST, SIZE, Style, known};
use crate::tree::NONE;

/// Sizes this close to each other are the same: sums of `f32` are no better than that.
pub(super) const SLACK: f32 = 1.0 / 1024.0;

/// A child in the flow of the box being laid out; `main` is along the flow, `cross` across it.
#[derive(Clone, Copy)]
pub(crate) struct Item {
    pub(super) node: u32,
    pub(super) align: Align,
    pub(super) stretched: bool,
    pub(super) floats: bool,
    pub(super) definite: bool,
    pub(super) by_ratio: bool,
    frozen: bool,
    grow: f32,
    shrink: f32,
    pads: f32,
    base: f32,
    pub(super) main: f32,
    least: f32,
    most: f32,
    excess: f32,
    pub(super) cross: f32,
    pub(super) cross_least: f32,
    pub(super) cross_most: f32,
    pub(super) rise: f32,
}

/// Where a line of items ends, and how much room it takes across.
#[derive(Clone, Copy)]
pub(crate) struct Line {
    pub(super) end: usize,
    pub(super) cross: f32,
    pub(super) rise: f32,
}

impl Item {
    fn is_by_baseline(&self) -> bool {
        self.align == Align::Baseline && !self.floats
    }
}

impl<C: Contents> Flow<'_, C> {
    pub(super) fn gaps(&self, from: usize, to: usize, gap: f32) -> f32 {
        gap * (to - from).saturating_sub(1) as f32
    }

    /// Puts the children in the flow on the stack; says if there are others that are not in it.
    pub(super) fn gather(&mut self, node: usize, inside: [f32; 2], definite: bool) -> bool {
        let style = &self.styles[node];
        let whole = [inside[0], if definite { inside[1] } else { f32::NAN }];
        let mut has_others = false;
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let asks = &self.styles[child];
            match asks.in_flow() {
                true => {
                    let item = match style.direction {
                        Axis::Across => self.beside(child, style, inside, whole),
                        Axis::Down => self.below(child, style, inside, whole),
                    };
                    self.items.push(item);
                }
                false => has_others = true,
            }
        }
        has_others
    }

    /// A child of a row, with the width it starts from; its height is NaN if the width decides.
    fn beside(&mut self, child: usize, style: &Style, inside: [f32; 2], whole: [f32; 2]) -> Item {
        let asks = &self.styles[child];
        let pads = asks.pads();
        let [across, down] = asks.follow(asks.pair(SIZE, whole));
        let limits = [asks.pair(LEAST, whole), asks.pair(MOST, whole)];
        let [least, most] = limits.map(|limit| asks.follow(limit));
        let stretched = asks.stretches(style, DOWN);
        let mut tall = limit(down, least[1], most[1]).max(pads[1]);
        if stretched && !style.wraps {
            tall = limit(whole[1], least[1], most[1]).max(pads[1]);
            tall = if whole[1].is_nan() { f32::NAN } else { tall };
        } else if down.is_nan() {
            tall = f32::NAN;
        }
        let basis = asks.points(BASIS, whole[0]);
        let mut base = known(basis, across);
        if base.is_nan() && asks.ratio > 0.0 {
            base = tall * asks.ratio;
        }
        if base.is_nan() {
            base = self.width_of(child, Room::Most, tall);
        }
        let base = base.max(pads[0]);
        let mut floor = limits[0][0];
        if floor.is_nan() && asks.scrolls == Some(Axis::Across) {
            floor = 0.0;
        }
        if floor.is_nan() && !basis.is_nan() {
            floor = self.least_width(child, across, most[0], tall);
        }
        let main = limit(base, known(floor, least[0]).max(least[0]), most[0]).max(pads[0]);
        let is_by_ratio = asks.ratio > 0.0 && asks.is_auto(SIZE + DOWN);
        Item {
            node: child as u32,
            align: asks.align_self.unwrap_or(style.align),
            stretched,
            floats: asks.margin_auto,
            definite: stretched || !down.is_nan(),
            by_ratio: is_by_ratio,
            frozen: false,
            grow: asks.grow,
            shrink: asks.shrink,
            pads: pads[0],
            base,
            main,
            least: floor.max(if floor.is_nan() { f32::NAN } else { pads[0] }),
            most: limits[1][0],
            excess: 0.0,
            cross: match (stretched && !style.wraps, is_by_ratio) {
                (true, _) => limit(inside[1], limits[0][1], limits[1][1]),
                (_, true) => f32::NAN,
                _ => tall,
            },
            cross_least: limits[0][1].max(pads[1]),
            cross_most: limits[1][1],
            rise: 0.0,
        }
    }

    /// The width a child of a row does not shrink past unless it says so.
    fn least_width(&mut self, child: usize, across: f32, most: f32, tall: f32) -> f32 {
        let least = self.width_of(child, Room::Least, tall);
        least.min(across).min(most)
    }

    /// A child of a column, with its width and the height it starts from.
    fn below(&mut self, child: usize, style: &Style, inside: [f32; 2], whole: [f32; 2]) -> Item {
        let asks = &self.styles[child];
        let pads = asks.pads();
        let [across, down] = asks.follow(asks.pair(SIZE, whole));
        let limits = [asks.pair(LEAST, whole), asks.pair(MOST, whole)];
        let [least, most] = limits.map(|limit| asks.follow(limit));
        let stretched = asks.stretches(style, ACROSS);
        let wide = match (stretched && !style.wraps, across.is_nan()) {
            (true, _) => limit(inside[0], limits[0][0], limits[1][0]),
            (_, false) => limit(across, least[0], most[0]),
            _ => {
                let room = Room::Within(limit(inside[0], least[0], most[0]));
                let tall = limit(down, least[1], most[1]);
                limit(self.width_of(child, room, tall), least[0], most[0])
            }
        };
        let wide = wide.max(pads[0]);
        let basis = asks.points(BASIS, whole[1]);
        let mut base = known(basis, down);
        if base.is_nan() && asks.ratio > 0.0 {
            base = wide / asks.ratio;
        }
        let is_definite = !base.is_nan();
        if base.is_nan() {
            base = self.height_at(child, wide);
        }
        let mut floor = limits[0][1];
        if floor.is_nan() && asks.scrolls == Some(Axis::Down) {
            floor = 0.0;
        }
        if !basis.is_nan() {
            let content = match down.is_nan() {
                true => self.height_at(child, wide),
                false => down,
            };
            floor = known(floor, content.min(most[1]));
            if inside[1].is_nan() {
                let grown = if asks.grow == 0.0 {
                    content.min(base)
                } else {
                    content
                };
                base = if asks.shrink == 0.0 {
                    grown.max(base)
                } else {
                    grown
                };
            }
        }
        let base = base.max(pads[1]);
        let main = limit(base, known(floor, least[1]).max(least[1]), most[1]).max(pads[1]);
        Item {
            node: child as u32,
            align: asks.align_self.unwrap_or(style.align),
            stretched,
            floats: asks.margin_auto,
            definite: is_definite || !whole[1].is_nan(),
            by_ratio: asks.ratio > 0.0 && !stretched && asks.is_auto(SIZE + ACROSS),
            frozen: false,
            grow: asks.grow,
            shrink: asks.shrink,
            pads: pads[1],
            base,
            main,
            least: floor.max(if floor.is_nan() { f32::NAN } else { pads[1] }),
            most: limits[1][1],
            excess: 0.0,
            cross: wide,
            cross_least: limits[0][0].max(pads[0]),
            cross_most: limits[1][0],
            rise: 0.0,
        }
    }

    /// Breaks a row's items into lines of a width, sizes them, and says how tall they are at all.
    pub(super) fn break_lines(&mut self, from: usize, style: &Style, width: f32) -> f32 {
        let to = self.items.len();
        let (mut start, mut height, mut count) = (from, 0.0, 0);
        while start < to {
            let line = self.line(start, to, style, width);
            (start, height, count) = (line.end, height + line.cross, count + 1);
        }
        height + style.gap * (count.max(1) - 1) as f32
    }

    /// The next line of items: as many as fit, at the size they have there.
    pub(super) fn line(&mut self, from: usize, to: usize, style: &Style, room: f32) -> Line {
        let end = self.last_that_fits(from, to, style, room);
        self.bend(from, end, style, room);
        let is_row = style.direction == Axis::Across;
        let (mut cross, mut rise) = (0.0_f32, f32::NAN);
        for at in from..end {
            let item = self.items[at];
            if is_row && item.cross.is_nan() {
                let ratio = self.styles[item.node as usize].ratio;
                let height = match item.by_ratio {
                    true => item.main / ratio,
                    false => self.height_at(item.node as usize, item.main),
                };
                self.items[at].cross = limit(height, item.cross_least, item.cross_most);
            }
            cross = cross.max(self.items[at].cross);
        }
        if is_row && self.shares_baseline(from, end) {
            rise = 0.0;
            for at in from..end {
                let item = self.items[at];
                if item.is_by_baseline() {
                    let size = [item.main, item.cross];
                    self.items[at].rise = self.rise_of(item.node as usize, size, item.definite);
                    rise = rise.max(self.items[at].rise);
                }
            }
            for item in &self.items[from..end] {
                let above = if item.is_by_baseline() {
                    rise - item.rise
                } else {
                    0.0
                };
                cross = cross.max(above + item.cross);
            }
        }
        Line { end, cross, rise }
    }

    fn last_that_fits(&self, from: usize, to: usize, style: &Style, room: f32) -> usize {
        if !style.wraps || room.is_nan() {
            return to;
        }
        let mut taken = self.items[from].main;
        for (at, item) in self.items[from + 1..to].iter().enumerate() {
            taken += style.gap + item.main;
            if taken > room + SLACK {
                return from + 1 + at;
            }
        }
        to
    }

    fn shares_baseline(&self, from: usize, to: usize) -> bool {
        let items = self.items[from..to].iter();
        items.filter(|item| item.is_by_baseline()).nth(1).is_some()
    }

    /// Grows or shrinks the items of a line until it is as long as the room there is.
    fn bend(&mut self, from: usize, to: usize, style: &Style, room: f32) {
        let gaps = self.gaps(from, to, style.gap);
        let (mut taken, mut grow, mut shrink) = (gaps, 0.0, 0.0);
        for item in &self.items[from..to] {
            (taken, grow, shrink) = (taken + item.main, grow + item.grow, shrink + item.shrink);
        }
        let grows = room > taken;
        let is_stiff = if grows { grow == 0.0 } else { shrink == 0.0 };
        if is_stiff || room.is_nan() || (room - taken).abs() <= SLACK {
            return;
        }
        let mut first = room - gaps;
        for at in from..to {
            let item = self.items[at];
            let (factor, is_held) = match grows {
                true => (item.grow, item.base > item.main),
                false => (item.shrink, item.base < item.main),
            };
            let is_frozen = factor == 0.0 || is_held;
            if !is_frozen && item.least.is_nan() {
                self.items[at].least = self.floor(at, style, grows);
            }
            self.items[at].frozen = is_frozen;
            first -= if is_frozen { item.main } else { item.base };
        }
        loop {
            let (mut free, mut factors, mut weights) = (room - gaps, 0.0, 0.0);
            for item in &self.items[from..to] {
                if item.frozen {
                    free -= item.main;
                    continue;
                }
                let factor = if grows { item.grow } else { item.shrink };
                free -= item.base;
                factors += factor;
                weights += factor * (item.base - item.pads);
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
                    true => item.grow / factors,
                    false if weights > 0.0 => item.shrink * (item.base - item.pads) / weights,
                    false => 0.0,
                };
                let wanted = item.base + free * share;
                item.main = limit(wanted, item.least, item.most).max(0.0);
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

    /// The size along the flow an item keeps when others need the room, as its content has it.
    fn floor(&mut self, at: usize, style: &Style, grows: bool) -> f32 {
        let item = self.items[at];
        let (child, asks) = (item.node as usize, &self.styles[item.node as usize]);
        if grows {
            return item.pads;
        }
        let own = if asks.is_auto(SIZE + style.direction as usize) {
            f32::NAN
        } else {
            item.base
        };
        let least = match style.direction {
            Axis::Across => self.least_width(child, own, item.most, item.cross),
            Axis::Down => self.height_at(child, item.cross).min(own).min(item.most),
        };
        least.max(item.pads)
    }
}

/// How far the first of `count` boxes is from the start, and what there is between two of them.
pub(super) fn spread(justify: Justify, free: f32, count: usize) -> (f32, f32) {
    let (open, count) = (free.max(0.0), count as f32);
    match justify {
        Justify::Start => (0.0, 0.0),
        Justify::Center => (free / 2.0, 0.0),
        Justify::End => (free, 0.0),
        Justify::Between if count < 2.0 => (0.0, 0.0),
        Justify::Between => (0.0, open / (count - 1.0)),
        Justify::Around => (open / count / 2.0, open / count),
        Justify::Evenly => (open / (count + 1.0), open / (count + 1.0)),
    }
}

//! The two walks that lay a tree out: sizes asked from the content up, places given from the top.

use crate::style::{AFTER, Align, Axis, BASIS, BEFORE, Justify, LEAST, MOST, SIZE, Style, known};
use crate::tree::{Answers, NONE, Node};

const ACROSS: usize = Axis::Across as usize;
const DOWN: usize = Axis::Down as usize;
/// Sizes this close to each other are the same: sums of `f32` are no better than that.
const SLACK: f32 = 1.0 / 1024.0;

/// How much room there is for a box across.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    Least,
    Most,
    Within(f32),
}

/// Measures the boxes that have content, without the padding they have around it.
pub trait Contents {
    fn width(&mut self, node: usize, room: Room) -> f32;
    fn height(&mut self, node: usize, width: f32) -> f32;
    fn baseline(&mut self, node: usize, width: f32) -> f32;
}

/// A child in the flow of the box being laid out; `main` is along the flow, `cross` across it.
#[derive(Clone, Copy)]
pub(crate) struct Item {
    node: u32,
    align: Align,
    stretched: bool,
    floats: bool,
    definite: bool,
    by_ratio: bool,
    frozen: bool,
    grow: f32,
    shrink: f32,
    pads: f32,
    base: f32,
    main: f32,
    least: f32,
    most: f32,
    excess: f32,
    cross: f32,
    cross_least: f32,
    cross_most: f32,
    rise: f32,
}

/// Where a line of items ends, and how much room it takes across.
#[derive(Clone, Copy)]
pub(crate) struct Line {
    end: usize,
    cross: f32,
    rise: f32,
}

pub(crate) struct Flow<'a, C> {
    pub nodes: &'a mut [Node],
    pub styles: &'a [Style],
    pub items: &'a mut Vec<Item>,
    pub lines: &'a mut Vec<Line>,
    pub contents: &'a mut C,
}

/// Holds a size to its limits, where NaN is a limit or a size that is not known.
fn limit(size: f32, least: f32, most: f32) -> f32 {
    match size.is_nan() {
        true => size,
        false => size.min(most).max(least),
    }
}

fn same(a: f32, b: f32) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// How far the first of `count` boxes is from the start, and what there is between two of them.
fn spread(justify: Justify, free: f32, count: usize) -> (f32, f32) {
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

impl<C: Contents> Flow<'_, C> {
    /// Gives the box everything hangs from its size in a window, and lays it out.
    pub fn fill(&mut self, root: usize, window: [f32; 2]) {
        let style = &self.styles[root];
        if style.hidden {
            return self.vanish(root);
        } else if style.absolute {
            return self.put_apart(root, style, &Style::default(), window);
        }
        let pads = style.pads();
        let least = style.follow(style.pair(LEAST, window));
        let most = style.follow(style.pair(MOST, window));
        let [width, height] = style.follow(style.pair(SIZE, window));
        let height = limit(height, least[1], most[1]);
        let mut width = limit(width, least[0], most[0]);
        if width.is_nan() {
            let room = Room::Within(limit(window[0], least[0], most[0]));
            width = limit(self.width_of(root, room, height), least[0], most[0]);
        }
        let width = width.max(pads[0]);
        let definite = !height.is_nan();
        let height = match definite {
            true => height,
            false => limit(self.height_at(root, width), least[1], most[1]),
        };
        self.put(
            root,
            style.moved(window),
            [width, height.max(pads[1])],
            definite,
        );
    }

    /// Lays a box out again in the size it has, if nothing did since what is in it changed.
    pub fn again(&mut self, node: usize) {
        let it = &self.nodes[node];
        if it.unplaced && !it.fresh {
            let [x, y, width, height] = it.place;
            self.put(node, [x, y], [width, height], it.definite);
        }
    }

    /// Whether a box that changed says all it had said to its parent, asked again.
    pub fn answers_as_before(&mut self, node: usize) -> bool {
        let it = &mut self.nodes[node];
        let old = std::mem::replace(&mut it.answers, Answers::NONE);
        let looked = std::mem::take(&mut it.looks);
        if old.lost || self.styles[node].hidden {
            return false;
        }
        let ([widest, for_widest], [narrowest, for_narrowest]) = (old.widest, old.narrowest);
        let [within, room, for_within] = old.within;
        let is_same = (widest.is_nan() || self.width_of(node, Room::Most, for_widest) == widest)
            && (narrowest.is_nan() || self.width_of(node, Room::Least, for_narrowest) == narrowest)
            && (within.is_nan() || self.width_of(node, Room::Within(room), for_within) == within);
        is_same
            && (looked || !self.nodes[node].looks)
            && (old.heights.iter())
                .all(|[width, height]| width.is_nan() || self.height_at(node, *width) == *height)
    }

    fn known_width(&self, node: usize, room: Room, height: f32) -> Option<f32> {
        let Node { answers, looks, .. } = &self.nodes[node];
        let (width, under) = match room {
            Room::Most => (answers.widest[0], answers.widest[1]),
            Room::Least => (answers.narrowest[0], answers.narrowest[1]),
            Room::Within(room) => {
                let [width, asked, under] = answers.within;
                let is_between = room <= asked && room >= width;
                (if is_between { width } else { f32::NAN }, under)
            }
        };
        let is_known = !width.is_nan() && (!looks || same(under, height));
        is_known.then_some(width)
    }

    fn keep_width(&mut self, node: usize, room: Room, height: f32, width: f32) {
        let answers = &mut self.nodes[node].answers;
        let lost = match room {
            Room::Most => std::mem::replace(&mut answers.widest, [width, height])[0],
            Room::Least => std::mem::replace(&mut answers.narrowest, [width, height])[0],
            Room::Within(room) => std::mem::replace(&mut answers.within, [width, room, height])[0],
        };
        answers.lost |= !lost.is_nan();
    }

    /// How wide a box is by its content, given room and its height, NaN when that is not known.
    fn width_of(&mut self, node: usize, room: Room, height: f32) -> f32 {
        if let Some(width) = self.known_width(node, room, height) {
            return width;
        }
        let style = &self.styles[node];
        let pads = style.pads();
        let it = &self.nodes[node];
        let inside = match room {
            Room::Within(width) => Room::Within((width - pads[0]).max(0.0)),
            room => room,
        };
        let under = (height - pads[1]).max(0.0);
        let under = if height.is_nan() { height } else { under };
        let width = match (it.measured, style.direction, inside) {
            (true, ..) => self.contents.width(node, inside),
            _ if it.first == NONE => 0.0,
            (_, Axis::Down, _) => self.widest_child(node, inside, under),
            (_, _, Room::Least) if style.scrolls == Some(Axis::Across) => 0.0,
            (_, _, Room::Within(room)) => {
                let most = self.width_of(node, Room::Most, height) - pads[0];
                match most <= room {
                    true => most,
                    false => room.max(self.width_of(node, Room::Least, height) - pads[0]),
                }
            }
            (_, _, room) => self.children_in_a_row(node, room, under),
        };
        let width = width + pads[0];
        self.keep_width(node, room, height, width);
        width
    }

    /// How wide children that share a row are together, or the widest if they may wrap.
    fn children_in_a_row(&mut self, node: usize, room: Room, height: f32) -> f32 {
        let style = &self.styles[node];
        let (mut sum, mut widest, mut count) = (0.0, 0.0_f32, 0);
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let asks = &self.styles[child];
            if !asks.in_flow() {
                continue;
            }
            let [across, down] = asks.follow(asks.pair(SIZE, [f32::NAN, height]));
            let least = asks.follow(asks.pair(LEAST, [f32::NAN, height]));
            let most = asks.follow(asks.pair(MOST, [f32::NAN, height]));
            let is_stretched = asks.stretches(style, DOWN) && !style.wraps;
            let down = limit(if is_stretched { height } else { down }, least[1], most[1]);
            let across = match across.is_nan() && asks.ratio > 0.0 {
                true => down * asks.ratio,
                false => across,
            };
            let basis = asks.points(BASIS, f32::NAN);
            let base = known(basis, across);
            let mut width = across;
            if width.is_nan() {
                let is_rigid = base.is_nan() && asks.shrink == 0.0;
                let room = if is_rigid { Room::Most } else { room };
                width = self.width_of(child, room, down);
                self.nodes[node].looks |= self.nodes[child].looks;
            }
            self.nodes[node].looks |= asks.ratio > 0.0;
            if !base.is_nan() {
                width = if asks.grow == 0.0 {
                    width.min(base)
                } else {
                    width
                };
                width = if asks.shrink == 0.0 {
                    width.max(base)
                } else {
                    width
                };
            }
            let width = limit(width, least[0], most[0]).max(asks.pads()[0]);
            (sum, widest, count) = (sum + width, widest.max(width), count + 1);
        }
        match style.wraps && room == Room::Least {
            true => widest,
            false => sum + style.gap * (count.max(1) - 1) as f32,
        }
    }

    fn widest_child(&mut self, node: usize, room: Room, height: f32) -> f32 {
        let mut widest = 0.0_f32;
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let asks = &self.styles[child];
            if !asks.in_flow() {
                continue;
            }
            let [mut width, down] = asks.follow(asks.pair(SIZE, [f32::NAN, height]));
            let least = asks.follow(asks.pair(LEAST, [f32::NAN, height]));
            let most = asks.follow(asks.pair(MOST, [f32::NAN, height]));
            if width.is_nan() {
                let room = match room {
                    Room::Within(width) => Room::Within(limit(width, least[0], most[0])),
                    room => room,
                };
                width = self.width_of(child, room, limit(down, least[1], most[1]));
                self.nodes[node].looks |= self.nodes[child].looks;
            }
            self.nodes[node].looks |= asks.ratio > 0.0;
            widest = widest.max(limit(width, least[0], most[0]).max(asks.pads()[0]));
        }
        widest
    }

    /// How tall a box is by its content when it is this wide.
    fn height_at(&mut self, node: usize, width: f32) -> f32 {
        let heights = &self.nodes[node].answers.heights;
        if let Some([_, height]) = heights.iter().find(|[asked, _]| *asked == width) {
            return *height;
        }
        let style = &self.styles[node];
        let pads = style.pads();
        let inside = (width - pads[0]).max(0.0);
        let it = &self.nodes[node];
        let height = if it.measured {
            self.contents.height(node, inside)
        } else if it.first == NONE {
            0.0
        } else {
            let from = self.items.len();
            self.gather(node, [inside, f32::NAN], false);
            let height = match style.direction {
                Axis::Across => self.break_lines(from, style, inside),
                Axis::Down => {
                    let mains = self.items[from..].iter().map(|item| item.main);
                    mains.sum::<f32>() + self.gaps(from, self.items.len(), style.gap)
                }
            };
            self.items.truncate(from);
            height
        };
        let height = height + pads[1];
        let answers = &mut self.nodes[node].answers;
        answers.lost |= !answers.heights[1][0].is_nan();
        answers.heights = [[width, height], answers.heights[0]];
        height
    }

    fn gaps(&self, from: usize, to: usize, gap: f32) -> f32 {
        gap * (to - from).saturating_sub(1) as f32
    }

    /// Puts the children in the flow on the stack; says if there are others that are not in it.
    fn gather(&mut self, node: usize, inside: [f32; 2], definite: bool) -> bool {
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
    fn break_lines(&mut self, from: usize, style: &Style, width: f32) -> f32 {
        let to = self.items.len();
        let (mut start, mut height, mut count) = (from, 0.0, 0);
        while start < to {
            let line = self.line(start, to, style, width);
            (start, height, count) = (line.end, height + line.cross, count + 1);
        }
        height + style.gap * (count.max(1) - 1) as f32
    }

    /// The next line of items: as many as fit, at the size they have there.
    fn line(&mut self, from: usize, to: usize, style: &Style, room: f32) -> Line {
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

    /// Puts a box somewhere in its parent, and what is in it where it goes if that is not known.
    fn put(&mut self, node: usize, at: [f32; 2], size: [f32; 2], definite: bool) {
        let it = &mut self.nodes[node];
        let is_same = it.place[2..] == size && it.definite == definite && !it.fresh;
        it.place = [at[0], at[1], size[0], size[1]];
        if is_same && !it.unplaced {
            return;
        }
        (it.definite, it.fresh, it.unplaced) = (definite, false, it.first != NONE);
        if it.first == NONE {
            return;
        }
        let style = &self.styles[node];
        let pads = style.pads();
        let inside = [(size[0] - pads[0]).max(0.0), (size[1] - pads[1]).max(0.0)];
        let (from, lines) = (self.items.len(), self.lines.len());
        let has_others = self.gather(node, inside, definite);
        if from < self.items.len() {
            self.put_children(from, lines, style, inside);
        }
        self.items.truncate(from);
        self.lines.truncate(lines);
        if has_others {
            self.put_others(node, style, size);
        }
        self.nodes[node].unplaced = false;
    }

    fn put_children(&mut self, from: usize, lines: usize, style: &Style, inside: [f32; 2]) {
        let main = style.direction as usize;
        let cross = 1 - main;
        let to = self.items.len();
        let (mut start, mut taken) = (from, 0.0);
        while start < to {
            let line = self.line(start, to, style, inside[main]);
            self.lines.push(line);
            (start, taken) = (line.end, taken + line.cross);
        }
        let count = self.lines.len() - lines;
        let free = inside[cross] - taken - style.gap * (count - 1) as f32;
        let mut across = style.padding[cross];
        start = from;
        for at in lines..lines + count {
            let line = self.lines[at];
            let room = match style.wraps {
                false => inside[cross],
                true => line.cross + free.max(0.0) / count as f32,
            };
            self.put_line(start, line, style, inside, across, room);
            across += room + style.gap;
            start = line.end;
        }
    }

    /// Gives the items of a line their places, in the room it has across.
    fn put_line(
        &mut self,
        from: usize,
        line: Line,
        style: &Style,
        inside: [f32; 2],
        across: f32,
        room: f32,
    ) {
        let main = style.direction as usize;
        let count = line.end - from;
        let (mut free, mut floating) = (inside[main] - self.gaps(from, line.end, style.gap), 0);
        for item in &self.items[from..line.end] {
            free -= item.main;
            floating += usize::from(item.floats);
        }
        free = if free.abs() <= SLACK { 0.0 } else { free };
        let is_floating = free > 0.0 && floating > 0;
        let (lead, between) = match is_floating {
            true => (0.0, 0.0),
            false => spread(style.justify, free, count),
        };
        let margin = if is_floating {
            free / (2 * floating) as f32
        } else {
            0.0
        };
        let mut along = style.padding[main] + lead;
        for at in from..line.end {
            let item = self.items[at];
            let child = item.node as usize;
            let asks = &self.styles[child];
            let mut size = [item.main; 2];
            size[1 - main] = match item.stretched {
                true => limit(room, item.cross_least, item.cross_most),
                false if item.by_ratio && main == DOWN => {
                    limit(item.main * asks.ratio, item.cross_least, item.cross_most)
                }
                false => item.cross,
            };
            let left = room - size[1 - main];
            let aside = match item.align {
                _ if item.floats => left / 2.0,
                Align::Stretch | Align::Start => 0.0,
                Align::Center => left / 2.0,
                Align::End => left,
                Align::Baseline => known(line.rise - item.rise, 0.0),
            };
            let margin = if item.floats { margin } else { 0.0 };
            let mut place = [along + margin; 2];
            place[1 - main] = across + aside;
            along += margin + item.main + margin + between + style.gap;
            if asks.has_insets() {
                let by = asks.moved(inside);
                place = [place[0] + by[0], place[1] + by[1]];
            }
            self.put(child, place, size, item.definite);
        }
    }

    /// Places the children that are out of the flow, and takes away the ones that do not show.
    fn put_others(&mut self, node: usize, style: &Style, size: [f32; 2]) {
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let asks = &self.styles[child];
            if asks.hidden {
                self.vanish(child);
            } else if asks.absolute {
                self.put_apart(child, asks, style, size);
            }
        }
    }

    /// Places a child that is out of the flow by its insets, or where the flow would start.
    fn put_apart(&mut self, child: usize, asks: &Style, style: &Style, whole: [f32; 2]) {
        let pads = asks.pads();
        let (before, after) = (asks.pair(BEFORE, whole), asks.pair(AFTER, whole));
        let least = asks.follow(asks.pair(LEAST, whole));
        let least = [least[0].max(pads[0]), least[1].max(pads[1])];
        let most = asks.follow(asks.pair(MOST, whole));
        let spots = [ACROSS, DOWN]
            .map(|axis| Spot::new(axis, [before[axis], after[axis]], whole[axis], asks, style));
        let mut size = asks.follow(asks.pair(SIZE, whole));
        for axis in [ACROSS, DOWN] {
            size = [0, 1].map(|axis| limit(size[axis], least[axis], most[axis]));
            if size[axis].is_nan() && spots[axis].stretches {
                size[axis] = spots[axis].room;
                size = asks.follow(size);
            }
        }
        size = [0, 1].map(|axis| limit(size[axis], least[axis], most[axis]));
        let definite = !size[1].is_nan();
        if size[0].is_nan() {
            let room = Room::Within(limit(spots[0].room, least[0], most[0]));
            size[0] = limit(self.width_of(child, room, size[1]), least[0], most[0]);
        }
        if size[1].is_nan() {
            size[1] = limit(self.height_at(child, size[0]), least[1], most[1]);
        }
        let at = [spots[0].place(size[0]), spots[1].place(size[1])];
        self.put(child, at, size, definite);
    }

    /// Leaves a box and all that is in it with no size, as if nobody had ever asked them anything.
    fn vanish(&mut self, node: usize) {
        let it = &mut self.nodes[node];
        if it.fresh && it.answers.is_empty() {
            return;
        }
        (it.fresh, it.unplaced, it.looks) = (true, true, false);
        (it.place, it.answers) = ([0.0; 4], Answers::NONE);
        let mut next = it.first;
        while next != NONE {
            self.vanish(next as usize);
            next = self.nodes[next as usize].next;
        }
    }

    /// How far the first baseline in a box of this size is from its top.
    fn rise_of(&mut self, node: usize, size: [f32; 2], definite: bool) -> f32 {
        let style = &self.styles[node];
        self.nodes[node].answers.lost = true;
        let rise = match self.nodes[node].measured {
            true => {
                let width = (size[0] - style.pads()[0]).max(0.0);
                style.padding[1] + self.contents.baseline(node, width)
            }
            false => self.rise_inside(node, size, definite),
        };
        match style.scrolls {
            Some(Axis::Down) => rise.clamp(0.0, size[1]),
            _ => rise,
        }
    }

    /// Has all that is above a box placed only to be measured go over what is in them again.
    fn unsettle(&mut self, mut above: u32) {
        while above != NONE && !self.nodes[above as usize].unplaced {
            self.nodes[above as usize].unplaced = true;
            above = self.nodes[above as usize].parent;
        }
    }

    /// The baseline of the first child that has one, or the bottom if there is no child.
    fn rise_inside(&mut self, node: usize, size: [f32; 2], definite: bool) -> f32 {
        let style = &self.styles[node];
        let [x, y, ..] = self.nodes[node].place;
        self.put(node, [x, y], size, definite);
        self.unsettle(self.nodes[node].parent);
        let mut first = NONE;
        let mut next = self.nodes[node].first;
        while next != NONE {
            let asks = &self.styles[next as usize];
            if asks.in_flow() {
                let is_by_baseline = asks.align_self.unwrap_or(style.align) == Align::Baseline;
                if style.direction == Axis::Down || (is_by_baseline && !asks.margin_auto) {
                    first = next;
                    break;
                }
                first = if first == NONE { next } else { first };
            }
            next = self.nodes[next as usize].next;
        }
        if first == NONE {
            return size[1];
        }
        let child = &self.nodes[first as usize];
        let ([_, y, width, height], definite) = (child.place, child.definite);
        let pads = style.pads();
        let by = self.styles[first as usize].moved([size[0] - pads[0], size[1] - pads[1]]);
        y - by[1] + self.rise_of(first as usize, [width, height], definite)
    }
}

impl Item {
    fn is_by_baseline(&self) -> bool {
        self.align == Align::Baseline && !self.floats
    }
}

/// Along one axis, where a box out of the flow may be, and what it does if it is larger than that.
struct Spot {
    ends: [f32; 2],
    room: f32,
    side: Align,
    stretches: bool,
    past: Past,
}

/// What a box larger than its spot may pass: any end, only the far one, or none of its parent.
#[derive(Clone, Copy)]
enum Past {
    Any,
    End,
    Within(f32),
}

impl Spot {
    fn new(axis: usize, insets: [f32; 2], whole: f32, asks: &Style, style: &Style) -> Self {
        let [before, after] = insets;
        let is_free = before.is_nan() && after.is_nan();
        let is_held = !before.is_nan() && !after.is_nan();
        let floats = is_held && asks.margin_auto;
        let own = asks.align_self;
        let side = if is_free && axis == style.direction as usize {
            match style.justify {
                Justify::Start | Justify::Between => Align::Start,
                Justify::End => Align::End,
                _ => Align::Center,
            }
        } else if is_free {
            own.unwrap_or(style.align)
        } else if floats {
            Align::Center
        } else if is_held && axis == DOWN {
            own.unwrap_or_default()
        } else if before.is_nan() {
            Align::End
        } else {
            Align::Start
        };
        let mut ends = match is_free {
            true => [style.padding[axis], whole - style.padding[axis + 2]],
            false => [known(before, 0.0), whole - known(after, 0.0)],
        };
        if is_held {
            ends[1] = ends[1].max(ends[0]);
        }
        let middle = (ends[0] + ends[1]) / 2.0;
        let room = match side {
            _ if !is_free => ends[1] - ends[0],
            Align::Center => 2.0 * middle.min(whole - middle),
            Align::End => ends[1],
            _ => whole - ends[0],
        };
        Self {
            ends,
            room: room.max(0.0),
            side,
            stretches: is_held && (axis == ACROSS || own.unwrap_or_default() == Align::Stretch),
            past: match (floats, axis) {
                (true, ACROSS) => Past::End,
                (false, DOWN) if is_held && own.is_some() => Past::Within(match style.scrolls {
                    Some(Axis::Down) => f32::INFINITY,
                    _ => whole,
                }),
                _ => Past::Any,
            },
        }
    }

    fn place(&self, size: f32) -> f32 {
        let [start, end] = self.ends;
        let free = end - start - size;
        let at = match self.side {
            Align::Center => start + free / 2.0,
            Align::End => start + free,
            _ => start,
        };
        match self.past {
            Past::End => at.max(start),
            Past::Within(whole) if free < 0.0 => at.min(whole.max(end) - size).max(start.min(0.0)),
            _ => at,
        }
    }
}

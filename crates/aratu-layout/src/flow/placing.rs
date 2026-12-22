//! Where the children go once their sizes are known.

use super::lines::{Line, SLACK, spread};
use super::{ACROSS, Contents, DOWN, Flow, Room, limit};
use crate::style::{AFTER, Align, Axis, BEFORE, Justify, LEAST, MOST, SIZE, Style, known};
use crate::tree::{Answers, NONE};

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

impl<C: Contents> Flow<'_, C> {
    /// Puts a box somewhere in its parent, and what is in it where it goes if that is not known.
    pub(super) fn put(&mut self, node: usize, at: [f32; 2], size: [f32; 2], definite: bool) {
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
    pub(super) fn put_apart(&mut self, child: usize, asks: &Style, style: &Style, whole: [f32; 2]) {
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
    pub(super) fn vanish(&mut self, node: usize) {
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
}

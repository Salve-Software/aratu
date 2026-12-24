use super::lines::{EPSILON, Line, justify_offsets, total_gap};
use super::{AvailableWidth, Flow, HORIZONTAL, Measure, VERTICAL, clamp_size};
use crate::grid::PixelStyle;
use crate::style::{Align, Axis, INSET_END, INSET_START, Justify, MAX, MIN, SIZE, or_if_nan};
use crate::tree::{MeasureCache, NONE};

struct InsetArea {
    ends: [f32; 2],
    room: f32,
    side: Align,
    stretches: bool,
    past: Overflow,
}

#[derive(Clone, Copy)]
enum Overflow {
    Any,
    End,
    Within(f32),
}

impl InsetArea {
    fn new(
        axis: usize,
        insets: [f32; 2],
        whole: f32,
        asks: PixelStyle<'_>,
        style: PixelStyle<'_>,
    ) -> Self {
        let [before, after] = insets;
        let is_free = before.is_nan() && after.is_nan();
        let is_held = !before.is_nan() && !after.is_nan();
        let floats = is_held && asks.margin_auto;
        let own = asks.align_self;
        let side = if is_free && axis == style.direction as usize {
            match style.justify {
                Justify::Start | Justify::Between => Align::Start,
                Justify::End | Justify::SafeEnd => Align::End,
                _ => Align::Center,
            }
        } else if is_free {
            own.unwrap_or(style.align)
        } else if floats {
            Align::Center
        } else if is_held && axis == VERTICAL {
            own.unwrap_or_default()
        } else if before.is_nan() {
            Align::End
        } else {
            Align::Start
        };
        let mut ends = if is_free {
            let pads = style.pads();
            [pads[axis], whole - pads[axis + 2]]
        } else {
            [or_if_nan(before, 0.0), whole - or_if_nan(after, 0.0)]
        };
        if is_held {
            ends[1] = ends[1].max(ends[0]);
        }
        let middle = f32::midpoint(ends[0], ends[1]);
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
            stretches: is_held && (axis == HORIZONTAL || own.unwrap_or_default() == Align::Stretch),
            past: match (floats, axis) {
                (true, HORIZONTAL) => Overflow::End,
                (false, VERTICAL) if is_held && own.is_some() => {
                    Overflow::Within(match style.scrolls {
                        Some(Axis::Vertical) => f32::INFINITY,
                        _ => whole,
                    })
                }
                _ => Overflow::Any,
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
            Overflow::End => at.max(start),
            Overflow::Within(whole) if free < 0.0 => {
                at.min(whole.max(end) - size).max(start.min(0.0))
            }
            _ => at,
        }
    }
}

impl<C: Measure> Flow<'_, C> {
    pub(super) fn place_node(&mut self, node: usize, at: [f32; 2], size: [f32; 2], definite: bool) {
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
        let style = self.style(node);
        let pads = style.padding_size();
        let inside = [(size[0] - pads[0]).max(0.0), (size[1] - pads[1]).max(0.0)];
        let (from, lines) = (self.items.len(), self.lines.len());
        let has_others = self.push_flow_items(node, inside, definite);
        if from < self.items.len() {
            self.place_children(from, lines, style, inside);
        }
        self.items.truncate(from);
        self.lines.truncate(lines);
        if has_others {
            self.place_absolute_children(node, style, size);
        }
        self.nodes[node].unplaced = false;
    }

    fn place_children(
        &mut self,
        from: usize,
        lines: usize,
        style: PixelStyle<'_>,
        inside: [f32; 2],
    ) {
        let main = style.direction as usize;
        let cross = 1 - main;
        let to = self.items.len();
        let (mut start, mut taken) = (from, 0.0);
        while start < to {
            let line = self.next_line(start, to, style, inside[main]);
            self.lines.push(line);
            (start, taken) = (line.end, taken + line.cross);
        }
        let count = self.lines.len() - lines;
        let gap = style.gap_size();
        let free = inside[cross] - taken - gap * (count - 1) as f32;
        let mut across = style.pads()[cross];
        start = from;
        for at in lines..lines + count {
            let line = self.lines[at];
            let room = if style.wraps {
                line.cross + free.max(0.0) / count as f32
            } else {
                inside[cross]
            };
            let [top, bottom] = [across, across + room].map(f32::round);
            self.place_line(start, line, style, inside, [top, bottom - top]);
            across += room + gap;
            start = line.end;
        }
    }

    fn place_line(
        &mut self,
        from: usize,
        line: Line,
        style: PixelStyle<'_>,
        inside: [f32; 2],
        [across, room]: [f32; 2],
    ) {
        let main = style.direction as usize;
        let (count, gap) = (line.end - from, style.gap_size());
        let (mut free, mut floating) = (inside[main] - total_gap(count, gap), 0);
        for item in &self.items[from..line.end] {
            free -= item.main;
            floating += usize::from(item.floats);
        }
        free = if free.abs() <= EPSILON { 0.0 } else { free };
        let is_floating = free > 0.0 && floating > 0;
        let (lead, between) = if is_floating {
            (0.0, 0.0)
        } else {
            justify_offsets(style.justify, free, count)
        };
        let margin = if is_floating {
            free / (2 * floating) as f32
        } else {
            0.0
        };
        let mut along = style.pads()[main] + lead;
        for at in from..line.end {
            let item = self.items[at];
            let child = item.node as usize;
            let asks = self.style(child);
            let mut size = [item.main; 2];
            size[1 - main] = match item.stretched {
                true => clamp_size(room, item.cross_least, item.cross_most),
                false if item.by_ratio && main == VERTICAL => {
                    let wide = asks.width_by_ratio(item.main);
                    clamp_size(wide, item.cross_least, item.cross_most)
                }
                false => item.cross,
            };
            let left = room - size[1 - main];
            let aside = match item.align {
                _ if item.floats => left / 2.0,
                Align::Stretch | Align::Start => 0.0,
                Align::Center => left / 2.0,
                Align::End => left,
                Align::Baseline => or_if_nan(line.rise - item.rise, 0.0),
            };
            let margin = if item.floats { margin } else { 0.0 };
            let mut place = [(along + margin).round(); 2];
            place[1 - main] = (across + aside).round();
            along += margin + item.main + margin + between + gap;
            if asks.has_insets() {
                let by = asks.relative_offset(inside);
                place = [place[0] + by[0], place[1] + by[1]];
            }
            self.place_node(child, place, size, item.definite);
        }
    }

    fn place_absolute_children(&mut self, node: usize, style: PixelStyle<'_>, size: [f32; 2]) {
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let asks = self.style(child);
            if asks.hidden {
                self.collapse(child);
            } else if asks.absolute {
                self.place_absolute(child, asks, style, size);
            }
        }
    }

    pub(super) fn place_absolute(
        &mut self,
        child: usize,
        asks: PixelStyle<'_>,
        style: PixelStyle<'_>,
        whole: [f32; 2],
    ) {
        let pads = asks.padding_size();
        let (before, after) = (
            asks.resolve_pair(INSET_START, whole),
            asks.resolve_pair(INSET_END, whole),
        );
        let least = asks.apply_ratio(asks.resolve_pair(MIN, whole));
        let least = [least[0].max(pads[0]), least[1].max(pads[1])];
        let most = asks.apply_ratio(asks.resolve_pair(MAX, whole));
        let spots = [HORIZONTAL, VERTICAL].map(|axis| {
            InsetArea::new(axis, [before[axis], after[axis]], whole[axis], asks, style)
        });
        let mut size = asks.apply_ratio(asks.resolve_pair(SIZE, whole));
        for axis in [HORIZONTAL, VERTICAL] {
            size = [0, 1].map(|axis| clamp_size(size[axis], least[axis], most[axis]));
            if size[axis].is_nan() && spots[axis].stretches {
                size[axis] = spots[axis].room;
                size = asks.apply_ratio(size);
            }
        }
        size = [0, 1].map(|axis| clamp_size(size[axis], least[axis], most[axis]));
        let definite = !size[1].is_nan();
        if size[0].is_nan() {
            let room = AvailableWidth::Definite(clamp_size(spots[0].room, least[0], most[0]));
            size[0] = clamp_size(self.content_width(child, room, size[1]), least[0], most[0]);
        }
        if size[1].is_nan() {
            size[1] = clamp_size(self.content_height(child, size[0]), least[1], most[1]);
        }
        let at = [0, 1].map(|axis| spots[axis].place(size[axis]).round());
        self.place_node(child, at, size, definite);
    }

    pub(super) fn collapse(&mut self, node: usize) {
        let it = &mut self.nodes[node];
        if it.fresh && it.answers.is_empty() {
            return;
        }
        (it.fresh, it.unplaced, it.looks) = (true, true, false);
        (it.place, it.answers) = ([0.0; 4], MeasureCache::NONE);
        let mut next = it.first;
        while next != NONE {
            self.collapse(next as usize);
            next = self.nodes[next as usize].next;
        }
    }
}

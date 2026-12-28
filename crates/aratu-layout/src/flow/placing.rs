use std::ops::Range;

use super::lines::{EPSILON, Line, justify_offsets, total_gap};
use super::{AvailableWidth, Flow, HORIZONTAL, VERTICAL, clamp_size};
use crate::grid::PixelStyle;
use crate::laid::Laid;
use crate::style::{Align, Axis, Justify, or_if_nan};
use crate::tree::{Marks, NONE};

struct InsetArea {
    ends: [f32; 2],
    margins: [f32; 2],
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
        margins: [f32; 2],
        whole: f32,
        asks: PixelStyle<'_>,
        style: PixelStyle<'_>,
    ) -> Self {
        let [before, after] = insets;
        let is_free = before.is_nan() && after.is_nan();
        let is_held = !before.is_nan() && !after.is_nan();
        let floats = asks
            .margins
            .are_auto(axis)
            .map(|is_auto| is_held && is_auto);
        let own = asks.align_self;
        let side = if is_free && axis == style.direction as usize {
            match style.justify {
                Justify::Start | Justify::SpaceBetween if style.reversed => Align::End,
                Justify::End | Justify::SafeEnd if style.reversed => Align::Start,
                Justify::Start | Justify::SpaceBetween => Align::Start,
                Justify::End | Justify::SafeEnd => Align::End,
                _ => Align::Center,
            }
        } else if is_free {
            own.unwrap_or(style.align)
        } else if floats == [true, true] {
            Align::Center
        } else if floats == [false, true] {
            Align::Start
        } else if floats == [false, false] && is_held && axis == VERTICAL {
            own.unwrap_or_default()
        } else if before.is_nan() || floats == [true, false] {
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
            margins,
            room: (room - margins[0] - margins[1]).max(0.0),
            side,
            stretches: is_held && (axis == HORIZONTAL || own.unwrap_or_default() == Align::Stretch),
            past: match (floats, axis) {
                ([true, true], HORIZONTAL) => Overflow::End,
                ([false, false], VERTICAL) if is_held && own.is_some() => {
                    let is_endless = style.scrolls.goes_along(Axis::Vertical);
                    Overflow::Within(if is_endless { f32::INFINITY } else { whole })
                }
                _ => Overflow::Any,
            },
        }
    }

    fn place(&self, size: f32) -> f32 {
        let [start, end] = self.ends;
        let [above, below] = self.margins;
        let size = above + size + below;
        let free = end - start - size;
        let at = match self.side {
            Align::Center => start + free / 2.0,
            Align::End => start + free,
            _ => start,
        };
        let at = match self.past {
            Overflow::End => at.max(start),
            Overflow::Within(whole) if free < 0.0 => {
                at.min(whole.max(end) - size).max(start.min(0.0))
            }
            _ => at,
        };
        at + above
    }
}

// Whether the children of a node would be placed in another way with the same height, if it was not
// that of their content, or if it was known before them.
#[derive(Clone, Copy, Default)]
pub(super) struct Inside {
    pub(super) has_others: bool,
    pub(super) minds_height: bool,
    pub(super) minds_if_known: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Placing {
    pub(super) first_item: usize,
    pub(super) first_line: usize,
    pub(super) taken: f32,
    pub(super) size: [f32; 2],
    pub(super) inside: [f32; 2],
    pub(super) is_given: bool,
}

impl Flow<'_> {
    pub(super) fn place_node(&mut self, node: usize, at: [f32; 2], size: [f32; 2], definite: bool) {
        let ways = self.nodes[node].ways;
        if ways.are_any() {
            if !ways.has(Marks::RULES) {
                return self.place_with_fractions(node, at, size, definite);
            }
            let room = self.room_of(size, definite);
            return self.place_arranged(node, [at[0], at[1], size[0], size[1]], room);
        }
        let it = &mut self.nodes[node];
        it.place = [at[0], at[1], size[0], size[1]];
        (it.definite, it.fresh) = (definite, false);
        if it.first == NONE {
            return;
        }
        let is_as_wide = it.laid_in[0] == size[0] && it.laid.holds_if(definite);
        let is_as_tall = it.laid_in[1] == size[1];
        if is_as_wide && (is_as_tall || self.holds_at_any_height(node)) {
            return;
        }
        let style = self.style(node);
        let inside = self.room_inside(node, style, size);
        let (from, lines) = (self.items.len(), self.lines.len());
        let found = self.push_flow_items(node, inside, definite);
        let placing = Placing {
            first_item: from,
            first_line: lines,
            taken: self.push_lines(from, style, inside[style.direction as usize]),
            size,
            inside,
            is_given: definite,
        };
        self.place_inside(node, style, placing, found);
        self.items.truncate(from);
        self.lines.truncate(lines);
    }

    pub(super) fn place_inside(
        &mut self,
        node: usize,
        style: PixelStyle<'_>,
        placing: Placing,
        found: Inside,
    ) {
        self.place_lines(style, placing);
        if found.has_others {
            self.place_absolute_children(node, style, placing.size);
        }
        let minds_height = found.minds_height
            || self.minds_own_height(node, placing.first_item)
            || self.is_height_told_on(node);
        if minds_height {
            self.note_height_minded(node);
        }
        let may_have_been_hidden = placing.size == [0.0; 2];
        if may_have_been_hidden {
            self.note_rearranged(node);
        }
        let it = &mut self.nodes[node];
        it.laid_in = placing.size;
        it.laid = Laid::new(placing.is_given, minds_height);
    }

    // A column whose height is given gives one to its children, and any of them may mind.
    fn is_height_told_on(&self, node: usize) -> bool {
        if self.styles.common(node).direction == Axis::Horizontal {
            return false;
        }
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = &self.nodes[next as usize];
            if child.has_rules() || child.laid.minds_height() {
                return true;
            }
            next = child.next;
        }
        false
    }

    #[cold]
    fn note_height_minded(&mut self, node: usize) {
        if self.nodes[node].is_laid_out() {
            self.note_rearranged(node);
        }
        let mut above = self.nodes[node].parent;
        while above != NONE && self.styles.common(above as usize).direction == Axis::Vertical {
            let it = &mut self.nodes[above as usize];
            let Some(laid) = it.laid.once_something_inside_minds() else {
                return;
            };
            it.laid = laid;
            if !(it.fresh || laid.holds_if(it.definite)) {
                self.found.to_check.push(above);
            }
            above = self.nodes[above as usize].parent;
        }
    }

    fn place_lines(&mut self, style: PixelStyle<'_>, placing: Placing) {
        let Placing {
            first_item: from,
            first_line: lines,
            inside,
            ..
        } = placing;
        let cross = 1 - style.direction as usize;
        let count = self.lines.len() - lines;
        let (gap, pads) = (style.cross_gap(), style.pads());
        let free = inside[cross] - placing.taken;
        let mut across = pads[cross];
        let mut start = from;
        for at in lines..lines + count {
            let line = self.lines[at];
            let room = if style.wraps {
                line.cross + free.max(0.0) / count as f32
            } else {
                inside[cross]
            };
            let [top, bottom] = [across, across + room].map(f32::round);
            self.place_line(start, line, style, [inside, [top, bottom - top]], pads);
            across += room + gap;
            start = line.end;
        }
    }

    fn place_line(
        &mut self,
        from: usize,
        line: Line,
        style: PixelStyle<'_>,
        [inside, [across, room]]: [[f32; 2]; 2],
        pads: [f32; 4],
    ) {
        let main = style.direction as usize;
        let (count, gap) = (line.end - from, style.main_gap());
        let (mut free, mut autos) = (inside[main] - total_gap(count, gap), 0);
        for item in &self.items[from..line.end] {
            free -= item.outer_main();
            autos += item.margins.count_auto(main);
        }
        free = if free.abs() <= EPSILON { 0.0 } else { free };
        let ((lead, between), share) = if free > 0.0 && autos > 0 {
            ((0.0, 0.0), free / autos as f32)
        } else {
            (
                justify_offsets(style.justify, free, count, style.reversed),
                0.0,
            )
        };
        let whole = pads[main] + inside[main] + pads[main + 2];
        let mut along = lead
            + if style.reversed {
                pads[main + 2]
            } else {
                pads[main]
            };
        for at in from..line.end {
            let item = self.items[at];
            let child = item.node as usize;
            let asks = self.style(child);
            let mut size = [item.main; 2];
            size[1 - main] = match item.stretched {
                true => clamp_size(room - item.cross_margins, item.cross_least, item.cross_most),
                false if item.by_ratio && main == VERTICAL => {
                    let wide = asks.width_by_ratio(item.main);
                    clamp_size(wide, item.cross_least, item.cross_most)
                }
                false => item.cross,
            };
            let left = room - size[1 - main] - item.cross_margins;
            let aside = match item.align {
                Align::Stretch | Align::Start => 0.0,
                Align::Center => left / 2.0,
                Align::End => left,
                Align::Baseline => or_if_nan(line.rise - item.rise, 0.0),
            };
            let mut around = [0.0, aside, 0.0];
            if item.margins.are_given() && item.has_room_around() {
                let items = from..line.end;
                around = self.room_around(at, items, style, inside[0], [share, left, aside]);
            }
            let [mut before, aside, mut after] = around;
            if style.reversed {
                std::mem::swap(&mut before, &mut after);
            }
            along += before;
            let start = if style.reversed {
                whole - along - item.main
            } else {
                along
            };
            let mut place = [start.round(); 2];
            place[1 - main] = (across + aside).round();
            along += item.main + after + between + gap;
            let by = asks.relative_offset(inside);
            place = [place[0] + by[0], place[1] + by[1]];
            self.place_node(child, place, size, item.definite);
        }
    }

    #[inline(never)]
    fn room_around(
        &self,
        at: usize,
        items: Range<usize>,
        style: PixelStyle<'_>,
        width: f32,
        [share, left, aside]: [f32; 3],
    ) -> [f32; 3] {
        let item = &self.items[at];
        let before = self.items[items.start..at].last().map(|item| item.margins);
        let is_last = || at + 1 == items.end;
        let margins = self.margins_between(item.node as usize, style, width, before, is_last);
        let main = style.direction as usize;
        item.room_before_aside_and_after(margins, main, [share, left], aside)
    }

    fn place_absolute_children(&mut self, node: usize, style: PixelStyle<'_>, size: [f32; 2]) {
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let asks = self.style(child);
            let is_line = asks.margins.cover_above() && !asks.margins.cover_sides();
            let is_under_a_row = || self.nodes[node].marks.has(Marks::UNDER_A_ROW);
            if asks.hidden || asks.absolute && is_line && !is_under_a_row() {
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
        self.resolve_padding(child, whole[0]);
        let pads = asks.padding_size();
        let (before, after) = (asks.insets_before(whole), asks.insets_after(whole));
        let least = asks.apply_ratio(asks.least(whole));
        let least = [least[0].max(pads[0]), least[1].max(pads[1])];
        let most = asks.apply_ratio(asks.most(whole));
        let margins = asks.margins(whole[0]);
        let spots = [HORIZONTAL, VERTICAL].map(|axis| {
            let insets = [before[axis], after[axis]];
            let margins = [margins[axis], margins[axis + 2]];
            InsetArea::new(axis, insets, margins, whole[axis], asks, style)
        });
        let mut size = asks.apply_ratio(asks.size(whole));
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
            let room = if asks.is_max_content() {
                AvailableWidth::MaxContent
            } else {
                AvailableWidth::Definite(clamp_size(spots[0].room, least[0], most[0]))
            };
            size[0] = clamp_size(self.content_width(child, room, size[1]), least[0], most[0]);
        }
        if size[1].is_nan() {
            size[1] = clamp_size(
                self.height_of_content(child, size[0], true),
                least[1],
                most[1],
            );
        }
        let at = [0, 1].map(|axis| spots[axis].place(size[axis]).round());
        self.place_node(child, at, size, definite);
    }

    // Asked after a layout from `root`, which places all but what is hidden or left out by rules.
    pub(crate) fn is_still_a_stray(&mut self, node: u32, root: usize) -> bool {
        let it = self.nodes.get(node as usize).filter(|it| !it.fresh);
        let parent = it.map_or(NONE, |it| it.parent);
        if parent == NONE || !self.nodes[parent as usize].fresh {
            return false;
        }
        let mut above = parent as usize;
        while self.nodes[above].parent != NONE && !self.styles.common(above).hidden {
            above = self.nodes[above].parent as usize;
        }
        let has_no_place = above == root || self.styles.common(above).hidden;
        if has_no_place {
            self.collapse(node as usize);
        }
        !has_no_place
    }

    pub(super) fn collapse(&mut self, node: usize) {
        let it = &self.nodes[node];
        if it.has_nothing_to_forget() && !it.has_places_inside() {
            return;
        }
        let [.., width, height] = it.place;
        let stays_as_large = [width, height] == [0.0; 2];
        if stays_as_large {
            self.note_rearranged(node);
        }
        if self.nodes[node].has_rules() {
            self.arranged.forget(self.rules.place(node));
        }
        self.nodes[node].forget_places();
        let mut next = self.nodes[node].first;
        while next != NONE {
            self.collapse(next as usize);
            next = self.nodes[next as usize].next;
        }
    }
}

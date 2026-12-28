use super::lines::{Item, total_gap};
use super::placing::Placing;
use super::{AvailableWidth, Flow, VERTICAL, clamp_size};
use crate::grid::PixelStyle;
use crate::style::{Axis, Scrolls, or_if_nan};
use crate::tree::{Marks, NONE, Node};

impl Flow<'_> {
    pub(super) fn cached_width(
        &self,
        node: usize,
        room: AvailableWidth,
        height: f32,
    ) -> Option<f32> {
        let Node { answers, looks, .. } = &self.nodes[node];
        let (width, under) = match room {
            AvailableWidth::MaxContent => (answers.widest[0], answers.widest[1]),
            AvailableWidth::MinContent => (answers.narrowest[0], answers.narrowest[1]),
            AvailableWidth::Definite(room) => {
                let [width, asked, under] = answers.within;
                let is_between = room <= asked && room >= width;
                (if is_between { width } else { f32::NAN }, under)
            }
        };
        let is_known = !width.is_nan() && (!looks || same(under, height));
        is_known.then_some(width)
    }

    pub(super) fn cache_width(
        &mut self,
        node: usize,
        room: AvailableWidth,
        height: f32,
        width: f32,
    ) {
        let answers = &mut self.nodes[node].answers;
        let lost = match room {
            AvailableWidth::MaxContent => {
                std::mem::replace(&mut answers.widest, [width, height])[0]
            }
            AvailableWidth::MinContent => {
                std::mem::replace(&mut answers.narrowest, [width, height])[0]
            }
            AvailableWidth::Definite(room) => {
                std::mem::replace(&mut answers.within, [width, room, height])[0]
            }
        };
        answers.lost |= !lost.is_nan();
    }

    pub(super) fn content_width(&mut self, node: usize, room: AvailableWidth, height: f32) -> f32 {
        let ways = self.nodes[node].ways;
        if ways.are_any() {
            if !ways.has(Marks::RULES) {
                return self.width_with_fractions(node, room, height);
            }
            return self.arranged_width(node, room, height);
        }
        if let Some(width) = self.cached_width(node, room, height) {
            return width;
        }
        let style = self.style(node);
        let pads = style.padding_size();
        let it = &self.nodes[node];
        let inside = match room {
            AvailableWidth::Definite(width) => AvailableWidth::Definite((width - pads[0]).max(0.0)),
            room => room,
        };
        let under = (height - pads[1]).max(0.0);
        let under = if height.is_nan() { height } else { under };
        let width = match (it.measured, style.direction, inside) {
            (true, ..) => self.text_width(node, inside),
            _ if it.first == NONE => 0.0,
            (.., AvailableWidth::MinContent) if style.scrolls.goes_along(Axis::Horizontal) => 0.0,
            (_, Axis::Vertical, _) => self.widest_child(node, inside, under),
            (_, _, AvailableWidth::Definite(room)) => {
                let most = self.content_width(node, AvailableWidth::MaxContent, height) - pads[0];
                if most <= room {
                    most
                } else {
                    room.max(self.content_width(node, AvailableWidth::MinContent, height) - pads[0])
                }
            }
            (_, _, room) => self.row_content_width(node, room, under),
        };
        let width = width + pads[0];
        self.cache_width(node, room, height, width);
        width
    }

    pub(super) fn text_width(&mut self, node: usize, room: AvailableWidth) -> f32 {
        let room = match room {
            AvailableWidth::Definite(width) => {
                AvailableWidth::Definite(self.styles.grid.points(width))
            }
            room => room,
        };
        let width = self.contents.width(node, room);
        self.styles.grid.pixels_that_fit_width(width)
    }

    fn row_content_width(&mut self, node: usize, room: AvailableWidth, height: f32) -> f32 {
        let style = self.style(node);
        let (mut sum, mut widest, mut count) = (0.0, 0.0_f32, 0);
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let asks = self.style(child);
            if !asks.in_flow() {
                continue;
            }
            let [across, down] = asks.apply_ratio(asks.size([f32::NAN, height]));
            let least = asks.apply_ratio(asks.least([f32::NAN, height]));
            let most = asks.apply_ratio(asks.most([f32::NAN, height]));
            let margins = asks.margin_size(f32::NAN);
            let is_stretched = asks.stretches(&style, VERTICAL) && !style.wraps;
            let down = if is_stretched {
                height - margins[1]
            } else {
                down
            };
            let down = clamp_size(down, least[1], most[1]);
            let across = if across.is_nan() && asks.ratio() > 0.0 {
                asks.width_by_ratio(down)
            } else {
                across
            };
            let basis = asks.basis(f32::NAN);
            let base = or_if_nan(basis, across);
            let mut width = across;
            if width.is_nan() {
                let is_rigid = base.is_nan() && style.shrink_of(asks) == 0.0;
                let room = if is_rigid {
                    AvailableWidth::MaxContent
                } else {
                    room
                };
                width = self.content_width(child, room, down);
                self.nodes[node].looks |= self.nodes[child].looks;
            }
            self.nodes[node].looks |= asks.ratio() > 0.0;
            if !base.is_nan() {
                width = if asks.grow == 0.0 {
                    width.min(base)
                } else {
                    width
                };
                width = if style.shrink_of(asks) == 0.0 {
                    width.max(base)
                } else {
                    width
                };
            }
            let width = clamp_size(width, least[0], most[0]).max(asks.padding_size()[0]);
            let width = width + margins[0];
            (sum, widest, count) = (sum + width, widest.max(width), count + 1);
        }
        if style.wraps && room == AvailableWidth::MinContent {
            widest
        } else {
            sum + style.main_gap() * (count.max(1) - 1) as f32
        }
    }

    pub(super) fn widest_child(&mut self, node: usize, room: AvailableWidth, height: f32) -> f32 {
        let mut widest = 0.0_f32;
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let asks = self.style(child);
            if !asks.in_flow() {
                continue;
            }
            let margins = if asks.margins.are_given() {
                self.margins_beside(child, node)
            } else {
                0.0
            };
            let [mut width, down] = asks.apply_ratio(asks.size([f32::NAN, height]));
            let least = asks.apply_ratio(asks.least([f32::NAN, height]));
            let most = asks.apply_ratio(asks.most([f32::NAN, height]));
            if width.is_nan() {
                let room = match room {
                    AvailableWidth::Definite(width) => {
                        let room = (width - margins).max(0.0);
                        AvailableWidth::Definite(clamp_size(room, least[0], most[0]))
                    }
                    room => room,
                };
                width = self.content_width(child, room, clamp_size(down, least[1], most[1]));
                self.nodes[node].looks |= self.nodes[child].looks;
            }
            self.nodes[node].looks |= asks.ratio() > 0.0;
            let width = clamp_size(width, least[0], most[0]).max(asks.padding_size()[0]);
            widest = widest.max(width + margins);
        }
        widest
    }

    #[inline(never)]
    fn margins_beside(&mut self, child: usize, around: usize) -> f32 {
        let (asks, around) = (self.style(child), self.style(around));
        if asks.stacking.borrows_padding() {
            self.lend_padding(child, around);
        }
        let [left, _, right, _] = asks.margins_in(around, f32::NAN);
        left + right
    }

    pub(super) fn width_inside(&mut self, node: usize, style: PixelStyle<'_>, room: f32) -> f32 {
        let goes_both_ways = style.scrolls == Scrolls::BothWays;
        if goes_both_ways && style.direction == Axis::Vertical {
            return room.max(self.widest_inside(node));
        }
        room
    }

    pub(super) fn room_inside(
        &mut self,
        node: usize,
        style: PixelStyle<'_>,
        size: [f32; 2],
    ) -> [f32; 2] {
        let room = style.inside_of(size);
        match style.scrolls {
            Scrolls::BothWays => self.room_both_ways(node, style, room),
            _ => room,
        }
    }

    #[cold]
    fn room_both_ways(
        &mut self,
        node: usize,
        style: PixelStyle<'_>,
        [width, height]: [f32; 2],
    ) -> [f32; 2] {
        match style.direction {
            Axis::Horizontal => {
                let tallest = self.height_of_lines(node, style, width);
                [width, height.max(tallest)]
            }
            Axis::Vertical => [self.width_inside(node, style, width), height],
        }
    }

    fn height_of_lines(&mut self, node: usize, style: PixelStyle<'_>, width: f32) -> f32 {
        let (from, lines) = (self.items.len(), self.lines.len());
        self.push_flow_items(node, [width, f32::NAN], false);
        let height = self.push_lines(from, style, width);
        self.items.truncate(from);
        self.lines.truncate(lines);
        height
    }

    pub(super) fn content_height(&mut self, node: usize, width: f32) -> f32 {
        self.height_of_content(node, width, false)
    }

    // Also places the children, if this is most likely the size that the node gets.
    pub(super) fn height_of_content(&mut self, node: usize, width: f32, is_final: bool) -> f32 {
        let ways = self.nodes[node].ways;
        if ways.are_any() {
            if !ways.has(Marks::RULES) {
                return self.height_with_fractions(node, width, is_final);
            }
            return self.arranged_height(node, width);
        }
        let heights = &self.nodes[node].answers.heights;
        if let Some([_, height]) = heights.iter().find(|[asked, _]| *asked == width) {
            return *height;
        }
        let Node {
            measured, first, ..
        } = self.nodes[node];
        let style = self.style(node);
        let pads = style.padding_size();
        let inside = self.width_inside(node, style, (width - pads[0]).max(0.0));
        let height = if measured {
            let height = self.contents.height(node, self.styles.grid.points(inside));
            self.styles.grid.pixels_that_fit_height(height)
        } else if first == NONE {
            0.0
        } else {
            let (from, lines) = (self.items.len(), self.lines.len());
            let found = self.push_flow_items(node, [inside, f32::NAN], false);
            let mut is_final = is_final && !found.minds_if_known;
            let (height, taken) = match style.direction {
                Axis::Horizontal => {
                    let height = self.push_lines(from, style, inside);
                    is_final &= !self.is_any_wide_by_height(from);
                    (height, height)
                }
                Axis::Vertical => {
                    let mains = self.items[from..].iter().map(Item::outer_main);
                    let gaps = total_gap(self.items.len() - from, style.main_gap());
                    let height = mains.sum::<f32>() + gaps;
                    is_final &= height >= 0.0;
                    let taken = is_final.then(|| self.push_lines(from, style, f32::NAN));
                    (height, taken.unwrap_or_default())
                }
            };
            if is_final {
                let placing = Placing {
                    first_item: from,
                    first_line: lines,
                    taken,
                    size: [width, height + pads[1]],
                    inside: [inside, height],
                    is_given: false,
                };
                self.place_inside(node, style, placing, found);
                if !self.nodes[node].fresh {
                    self.found.to_check.push(node as u32);
                }
            }
            self.items.truncate(from);
            self.lines.truncate(lines);
            height
        };
        let height = height + pads[1];
        let answers = &mut self.nodes[node].answers;
        answers.lost |= !answers.heights[1][0].is_nan();
        answers.heights = [[width, height], answers.heights[0]];
        height
    }
}

fn same(a: f32, b: f32) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

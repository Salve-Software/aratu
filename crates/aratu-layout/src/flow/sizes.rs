//! How wide a node is in some room, and how tall at a width.

use super::{Contents, DOWN, Flow, Room, limit};
use crate::style::{Axis, BASIS, LEAST, MOST, SIZE, known};
use crate::tree::{NONE, Node};

impl<C: Contents> Flow<'_, C> {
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
    pub(super) fn width_of(&mut self, node: usize, room: Room, height: f32) -> f32 {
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
    pub(super) fn height_at(&mut self, node: usize, width: f32) -> f32 {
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
}

fn same(a: f32, b: f32) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

//! Nodes that lay out their children by rules of their own.

pub(crate) mod answers;
mod contents;

use super::{AvailableWidth, Flow};
use crate::arrange::{Arrange, Children, Extent, Room, Size};
use crate::laid::Laid;
use crate::style_ref::StyleRef;
use crate::tree::{NONE, Node};
use answers::{Answer, Claims, most_of};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Intent {
    Measure,
    LayOut,
}

fn pixels(size: Size, scale: f32) -> [f32; 2] {
    [size.width * scale, size.height * scale]
}

fn is_rounded_from(whole: Size, [width, height]: [f32; 2]) -> bool {
    (width - whole.width).abs() < 1.0 && (height - whole.height).abs() < 1.0
}

impl<'a> Flow<'a> {
    fn again(&mut self) -> Flow<'_> {
        Flow {
            nodes: self.nodes,
            styles: self.styles,
            rules: self.rules,
            arranged: self.arranged,
            items: self.items,
            lines: self.lines,
            found: self.found,
            contents: self.contents,
        }
    }

    fn ask<Said>(
        &mut self,
        node: usize,
        place: usize,
        intent: Intent,
        question: impl FnOnce(&'a dyn Arrange, &mut Children<'_>) -> Said,
    ) -> Said {
        let rules = self.rules.at(place);
        let mut children = Children {
            flow: self.again(),
            node,
            intent,
        };
        question(rules, &mut children)
    }

    fn arranged_size(&mut self, node: usize, room: Room, intent: Intent) -> Size {
        let place = self.rules.place(node);
        let known = self.known_size(node, place, room);
        known.unwrap_or_else(|| self.solve(node, place, room, intent))
    }

    fn solve(&mut self, node: usize, place: usize, room: Room, intent: Intent) -> Size {
        let size = self.ask(node, place, intent, |rules, children| match intent {
            Intent::Measure => rules.size(room, children),
            Intent::LayOut => rules.lay_out(room, children),
        });
        let answer = Answer { room, size };
        self.arranged.keep(place, answer);
        self.nodes[node].answers.lost = true;
        if intent == Intent::LayOut {
            let laid_in = pixels(size, self.styles.grid.scale());
            self.note_inside(node, place, answer, laid_in);
        }
        size
    }

    pub(super) fn placed_in(&self, node: usize) -> Room {
        let Node {
            place, definite, ..
        } = self.nodes[node];
        let placed = self.arranged.placed(self.rules.place(node));
        placed.map_or_else(
            || self.room_of([place[2], place[3]], definite),
            |placed| placed.room,
        )
    }

    pub(super) fn arranged_width(&mut self, node: usize, room: AvailableWidth, height: f32) -> f32 {
        let grid = self.styles.grid;
        let width = match room {
            AvailableWidth::MinContent => Extent::Least,
            AvailableWidth::MaxContent => Extent::Free,
            AvailableWidth::Definite(width) => Extent::AtMost(grid.points(width)),
        };
        let height = if height.is_nan() {
            Extent::Free
        } else {
            Extent::Exact(grid.points(height))
        };
        let place = self.rules.place(node);
        let is_as_wide = self.relies_on(node, place, Claims::IS_AS_WIDE_AT_ANY_HEIGHT);
        self.nodes[node].looks = !is_as_wide;
        let room = Room::new(width, height);
        grid.round_up(self.arranged_size(node, room, Intent::Measure).width)
    }

    pub(super) fn arranged_height(&mut self, node: usize, width: f32) -> f32 {
        let grid = self.styles.grid;
        let room = Room::of_width(grid.points(width));
        grid.round_up(self.arranged_size(node, room, Intent::Measure).height)
    }

    pub(super) fn room_of(&self, [width, height]: [f32; 2], definite: bool) -> Room {
        let grid = self.styles.grid;
        let height = if definite {
            Extent::Exact(grid.points(height))
        } else {
            Extent::Free
        };
        Room::new(Extent::Exact(grid.points(width)), height)
    }

    pub(super) fn place_arranged(&mut self, node: usize, place: [f32; 4], room: Room) {
        let [.., width, height] = place;
        self.note_place(node, place, room);
        self.place_inside_arranged(node, Size::new(width, height), room);
    }

    fn note_place(&mut self, node: usize, place: [f32; 4], room: Room) {
        let it = &mut self.nodes[node];
        it.place = place;
        it.definite = room.has_given_height();
        it.fresh = false;
    }

    // The size is in whole pixels, which depend on where the node is.
    fn place_inside_arranged(&mut self, node: usize, size: Size, room: Room) {
        let place = self.rules.place(node);
        let Node { first, laid_in, .. } = self.nodes[node];
        if first == NONE {
            let size = Node::NO_SIZE.into();
            self.arranged.note_placed(place, Answer { room, size });
            return;
        }
        let placed = self.arranged.placed(place);
        let placed = placed.filter(|_| is_rounded_from(size, laid_in));
        if !placed.is_some_and(|placed| self.holds_in(node, place, placed, room)) {
            self.lay_out_inside(node, place, size, room);
        }
        if self.rules.has_untold(node) {
            self.place_untold(node, size.into());
        }
    }

    fn lay_out_inside(&mut self, node: usize, place: usize, size: Size, room: Room) {
        let grid = self.styles.grid;
        let noted = self.noted_size(node, place, room);
        let taken = noted.unwrap_or_else(|| self.solve(node, place, room, Intent::LayOut));
        let answer = Answer { room, size: taken };
        let in_pixels = pixels(taken, grid.scale());
        let is_taken = is_rounded_from(size, in_pixels);
        if noted.is_none() && is_taken {
            return;
        }
        let (given, laid_in) = if is_taken {
            (taken, in_pixels)
        } else {
            let given = Size::new(grid.points(size.width), grid.points(size.height));
            (given, size.into())
        };
        self.ask(node, place, Intent::LayOut, |rules, children| {
            rules.place(room, given, children);
        });
        self.note_inside(node, place, answer, laid_in);
    }

    fn note_inside(&mut self, node: usize, place: usize, answer: Answer, laid_in: [f32; 2]) {
        self.arranged.note_placed(place, answer);
        let it = &mut self.nodes[node];
        let was_laid_out = it.is_laid_out();
        (it.laid_in, it.laid) = (laid_in, Laid::Given);
        let may_have_been_hidden = laid_in == [0.0; 2];
        if was_laid_out || may_have_been_hidden {
            self.note_rearranged(node);
        }
    }

    // The children that rules do not get to know of.
    fn place_untold(&mut self, node: usize, size: [f32; 2]) {
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            if self.styles.common(child).hidden {
                self.collapse(child);
            } else if self.nodes[child].covers {
                self.resolve_padding(child, size[0]);
                self.place_node(child, [0.0; 2], size, true);
            }
            next = self.nodes[child].next;
        }
    }

    pub(super) fn baseline_of_arranged(
        &mut self,
        node: usize,
        size: [f32; 2],
        definite: bool,
    ) -> f32 {
        let room = self.room_of(size, definite);
        let grid = self.styles.grid;
        let points = size.map(|side| grid.points(side));
        let baseline = self.baseline_in(node, room, points.into());
        baseline.map_or(size[1], |baseline| grid.round_half_up(baseline))
    }

    pub(crate) fn styles_inside(&self, node: usize) -> impl Iterator<Item = StyleRef<'a>> {
        let mut next = self.nodes[node].first;
        std::iter::from_fn(move || {
            let child = (next != NONE).then_some(next as usize)?;
            next = self.nodes[child].next;
            Some(self.styles.said_by(child))
        })
    }

    pub(crate) fn width_in(&mut self, node: usize, room: Room) -> f32 {
        if self.nodes[node].has_rules() {
            let place = self.rules.place(node);
            if self.relies_on(node, place, Claims::IS_AS_WIDE_AT_ANY_HEIGHT) {
                let room = room.with_endless_height();
                return self.arranged_size(node, room, Intent::Measure).width;
            }
        }
        self.size_in(node, room, Intent::Measure).width
    }

    pub(crate) fn size_in(&mut self, node: usize, room: Room, intent: Intent) -> Size {
        let it = &self.nodes[node];
        if it.has_rules() {
            return self.arranged_size(node, room, intent);
        }
        let grid = self.styles.grid;
        let known_height = match room.height() {
            Extent::Exact(height) => grid.snap(height),
            _ => f32::NAN,
        };
        let available = match room.width() {
            Extent::Exact(_) => None,
            Extent::AtMost(width) => Some(AvailableWidth::Definite(grid.snap(width))),
            Extent::Least => Some(AvailableWidth::MinContent),
            Extent::Free => Some(AvailableWidth::MaxContent),
        };
        let width = available.map_or(most_of(room.width()), |available| {
            grid.points(self.content_width(node, available, known_height))
        });
        if let Extent::Exact(height) = room.height() {
            return Size { width, height };
        }
        let is_final = intent == Intent::LayOut;
        let height = grid.points(self.height_of_content(node, grid.snap(width), is_final));
        Size::new(width, height.min(most_of(room.height())))
    }

    pub(crate) fn baseline_in(&mut self, node: usize, room: Room, size: Size) -> Option<f32> {
        if self.nodes[node].has_rules() {
            let place = self.rules.place(node);
            if self.noted_size(node, place, room).is_none() {
                self.solve(node, place, room, Intent::Measure);
            }
            return self.ask(node, place, Intent::Measure, |rules, children| {
                rules.baseline(room, size, children)
            });
        }
        let grid = self.styles.grid;
        let is_definite = room.has_given_height();
        let pixels = <[f32; 2]>::from(size).map(|side| grid.round_half_up(side));
        Some(grid.points(self.baseline_of(node, pixels, is_definite)))
    }

    pub(crate) fn leave_out(&mut self, node: usize) {
        self.collapse(node);
    }

    #[expect(clippy::inline_always, reason = "a frame goes in registers then")]
    #[inline(always)]
    pub(crate) fn place_in(
        &mut self,
        node: usize,
        room: Room,
        [x, y]: [f32; 2],
        [width, height]: [f32; 2],
    ) {
        let grid = self.styles.grid;
        let at = [x, y].map(|start| grid.round_half_up(start));
        let end = [x + width, y + height].map(|end| grid.round_half_up(end));
        let place = [at[0], at[1], end[0] - at[0], end[1] - at[1]];
        self.note_place(node, place, room);
        let [.., width, height] = place;
        if self.nodes[node].has_rules() {
            self.place_inside_arranged(node, Size::new(width, height), room);
        } else if self.nodes[node].first != NONE {
            self.place_node(node, at, [width, height], room.has_given_height());
        }
    }
}

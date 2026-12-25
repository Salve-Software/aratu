//! Nodes that lay out their children by rules of their own.

use super::{AvailableWidth, Flow};
use crate::arrange::{Arrange, Children, Extent, Room};
use crate::laid::Laid;
use crate::style::Axis;
use crate::style_ref::StyleRef;
use crate::tree::{MeasureCache, NONE, Node};

const ANSWERS: usize = 2;
const NEAR: f32 = 1.0 / 1024.0;

#[derive(Default)]
pub(crate) struct Arranged {
    answers: Vec<Answers>,
    pub(crate) kids: Vec<Kid>,
    pub(crate) notes: Vec<[f32; 4]>,
}

#[derive(Clone, Copy)]
pub(crate) struct Kid {
    pub(crate) node: u32,
    pub(crate) is_placed: bool,
}

// The last one comes first, and the notes on the children are of it.
#[derive(Clone, Copy, Default)]
struct Answers {
    last: [Option<Answer>; ANSWERS],
    has_lost: bool,
    placed: Option<Answer>,
    relies_on: Claims,
}

#[derive(Clone, Copy)]
struct Answer {
    room: Room,
    size: [f32; 2],
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Claims(u8);

impl Claims {
    fn is_same_if_given(axis: Axis) -> Self {
        Self(1 << axis as u8)
    }

    fn wraps_content(axis: Axis) -> Self {
        Self(4 << axis as u8)
    }

    fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

fn same(one: f32, other: f32) -> bool {
    one == other || one.is_nan() && other.is_nan()
}

fn near(one: f32, other: f32) -> bool {
    (one - other).abs() < NEAR
}

impl Answer {
    fn claims_along(&self, axis: Axis, asked: Extent) -> Option<Claims> {
        let known = [self.room.width, self.room.height][axis as usize];
        let size = self.size[axis as usize];
        match (known, asked) {
            _ if known == asked => Some(Claims::default()),
            (Extent::AtMost(known), Extent::AtMost(room)) => {
                let is_less = room <= known && size <= room + NEAR;
                is_less.then(Claims::default)
            }
            (Extent::Free, Extent::AtMost(room)) => {
                (size <= room + NEAR).then(|| Claims::wraps_content(axis))
            }
            (Extent::AtMost(_) | Extent::Free, Extent::Exact(given)) => {
                let is_own = near(size, given) && size <= most_of(known) + NEAR;
                is_own.then(|| Claims::is_same_if_given(axis))
            }
            _ => None,
        }
    }

    fn claims_in(&self, room: Room) -> Option<Claims> {
        let across = self.claims_along(Axis::Horizontal, room.width)?;
        let down = self.claims_along(Axis::Vertical, room.height)?;
        let mut whole = self.room.whole.iter().zip(room.whole);
        let is_whole_same = whole.all(|(one, other)| same(*one, other));
        is_whole_same.then(|| across.and(down))
    }
}

impl Answers {
    fn keep(&mut self, answer: Answer) {
        self.has_lost |= self.last[ANSWERS - 1].is_some();
        self.last.rotate_right(1);
        self.last[0] = Some(answer);
    }
}

impl Arranged {
    pub(crate) fn reach(&mut self, nodes: usize) {
        self.notes.resize(nodes, [0.0; 4]);
    }

    pub(crate) fn truncate(&mut self, nodes: usize) {
        self.notes.truncate(nodes);
        self.notes.shrink_to_fit();
    }

    pub(crate) fn forget(&mut self, place: usize) {
        if let Some(answers) = self.answers.get_mut(place) {
            *answers = Answers::default();
        }
    }

    pub(crate) fn forget_all(&mut self) {
        self.answers.fill(Answers::default());
    }

    fn at(&mut self, place: usize) -> &mut Answers {
        if place >= self.answers.len() {
            self.answers.resize(place + 1, Answers::default());
        }
        &mut self.answers[place]
    }

    pub(crate) fn bytes(&self) -> usize {
        self.answers.capacity() * size_of::<Answers>()
            + self.kids.capacity() * size_of::<Kid>()
            + self.notes.capacity() * size_of::<[f32; 4]>()
    }
}

fn most_of(extent: Extent) -> f32 {
    match extent {
        Extent::Exact(size) | Extent::AtMost(size) => size,
        Extent::Least | Extent::Free => f32::INFINITY,
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static KEEPS_ANSWERS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

#[cfg(test)]
fn keeps_answers() -> bool {
    KEEPS_ANSWERS.get()
}

#[cfg(not(test))]
const fn keeps_answers() -> bool {
    true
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
            to_check: self.to_check,
            contents: self.contents,
        }
    }

    fn ask<Said>(
        &mut self,
        node: usize,
        question: impl FnOnce(&'a dyn Arrange, &mut Children<'_>) -> Said,
    ) -> Said {
        let first = self.arranged.kids.len();
        let mut next = self.nodes[node].first;
        while next != NONE {
            if !(self.styles.common(next as usize).hidden || self.nodes[next as usize].covers) {
                let kid = Kid {
                    node: next,
                    is_placed: false,
                };
                self.arranged.kids.push(kid);
            }
            next = self.nodes[next as usize].next;
        }
        let count = self.arranged.kids.len() - first;
        let rules = self.rules.of(node);
        let flow = self.again();
        let mut children = Children {
            flow,
            node,
            first,
            count,
        };
        let said = question(rules, &mut children);
        self.arranged.kids.truncate(first);
        said
    }

    fn are_true(&self, node: usize, claims: Claims) -> bool {
        if claims == Claims::default() {
            return true;
        }
        let (rules, inside) = (self.rules.of(node), self.rules.inside(node));
        let is_same_if_given = |axis| {
            !claims.has(Claims::is_same_if_given(axis))
                || rules.is_same_if_given(axis, self.style_of(node), inside)
        };
        let wraps_content = |axis| {
            let has_most = axis == Axis::Horizontal && inside.has_most_in_flexbox;
            !claims.has(Claims::wraps_content(axis)) || rules.wraps_content() && !has_most
        };
        [Axis::Horizontal, Axis::Vertical]
            .into_iter()
            .all(|axis| is_same_if_given(axis) && wraps_content(axis))
    }

    fn holds_in(&mut self, node: usize, answer: &Answer, room: Room) -> bool {
        let claims = answer.claims_in(room).filter(|_| keeps_answers());
        let claims = claims.filter(|claims| self.are_true(node, *claims));
        if let Some(claims) = claims {
            let answers = self.arranged.at(self.rules.place(node));
            answers.relies_on = answers.relies_on.and(claims);
        }
        claims.is_some()
    }

    fn known_size(&mut self, node: usize, room: Room, newest: usize) -> Option<[f32; 2]> {
        let known = self.arranged.at(self.rules.place(node)).last;
        let mut known = known[..newest].iter().flatten();
        let answer = known.find(|answer| self.holds_in(node, answer, room));
        answer.map(|answer| answer.size)
    }

    fn arranged_size(&mut self, node: usize, room: Room) -> [f32; 2] {
        let known = self.known_size(node, room, ANSWERS);
        known.unwrap_or_else(|| self.solve(node, room))
    }

    fn solve(&mut self, node: usize, room: Room) -> [f32; 2] {
        let size = self.ask(node, |rules, children| rules.size(room, children));
        let place = self.rules.place(node);
        self.arranged.at(place).keep(Answer { room, size });
        self.nodes[node].answers.lost = true;
        size
    }

    pub(super) fn placed_in(&mut self, node: usize) -> Room {
        let Node {
            place, definite, ..
        } = self.nodes[node];
        let placed = self.arranged.at(self.rules.place(node)).placed;
        placed.map_or_else(
            || self.room_of([place[2], place[3]], definite),
            |placed| placed.room,
        )
    }

    fn has_notes_for(&mut self, node: usize, room: Room) -> bool {
        self.known_size(node, room, 1).is_some()
    }

    fn note_for(&mut self, node: usize, room: Room) {
        if !self.has_notes_for(node, room) {
            self.solve(node, room);
        }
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
        let room = Room {
            width,
            height,
            ..Room::FREE
        };
        grid.round_up(self.arranged_size(node, room)[0])
    }

    pub(super) fn arranged_height(&mut self, node: usize, width: f32) -> f32 {
        let grid = self.styles.grid;
        let room = Room::of_width(grid.points(width));
        grid.round_up(self.arranged_size(node, room)[1])
    }

    // What was said last is asked last again, for the children are most often placed by it.
    pub(super) fn is_arranged_the_same(&mut self, node: usize) -> bool {
        let place = self.rules.place(node);
        let known = std::mem::take(self.arranged.at(place));
        self.nodes[node].answers = MeasureCache::NONE;
        let is_hidden = self.styles.common(node).hidden;
        if known.has_lost || is_hidden || !self.are_true(node, known.relies_on) {
            return false;
        }
        let answers = self.arranged.at(place);
        answers.placed = known.placed;
        answers.relies_on = known.relies_on;
        let mut answers = known.last.iter().rev().flatten();
        answers.all(|answer| self.arranged_size(node, answer.room) == answer.size)
    }

    pub(super) fn room_of(&self, [width, height]: [f32; 2], definite: bool) -> Room {
        let grid = self.styles.grid;
        Room {
            width: Extent::Exact(grid.points(width)),
            height: if definite {
                Extent::Exact(grid.points(height))
            } else {
                Extent::Free
            },
            ..Room::FREE
        }
    }

    pub(super) fn place_arranged(&mut self, node: usize, at: [f32; 2], size: [f32; 2], room: Room) {
        let points = size.map(|side| self.styles.grid.points(side));
        let place = self.rules.place(node);
        let it = &mut self.nodes[node];
        let is_same = it.laid_in == size;
        it.place = [at[0], at[1], size[0], size[1]];
        it.definite = matches!(room.height, Extent::Exact(_));
        if it.first == NONE {
            (it.fresh, it.laid_in) = (false, size);
            self.arranged.at(place).placed = Some(Answer { room, size: points });
            return;
        }
        if is_same && self.is_placed_in(node, room) {
            return;
        }
        let it = &mut self.nodes[node];
        (it.fresh, it.laid_in) = (false, Node::NO_SIZE);
        self.note_for(node, room);
        let answers = self.arranged.at(place);
        answers.placed = answers.last[0].map(|last| Answer { room, ..last });
        self.ask(node, |rules, children| {
            rules.place(room, points, children);
            children.collapse_unplaced();
        });
        self.place_untold(node, size);
        (self.nodes[node].laid_in, self.nodes[node].laid) = (size, Laid::Given);
    }

    fn is_placed_in(&mut self, node: usize, room: Room) -> bool {
        let placed = self.arranged.at(self.rules.place(node)).placed;
        placed.is_some_and(|placed| self.holds_in(node, &placed, room))
    }

    // The children that rules do not get to know of.
    fn place_untold(&mut self, node: usize, size: [f32; 2]) {
        let mut next = self.nodes[node].first;
        while next != NONE {
            let child = next as usize;
            if self.styles.common(child).hidden {
                self.collapse(child);
            } else if self.nodes[child].covers {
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
        let baseline = self.baseline_in(node, room, points);
        baseline.map_or(size[1], |baseline| grid.round_half_up(baseline))
    }

    pub(crate) fn style_of(&self, node: usize) -> StyleRef<'a> {
        let common = self.styles.common(node);
        StyleRef {
            common,
            rare: self.styles.rare_of(common),
        }
    }

    pub(crate) fn styles_inside(&self, node: usize) -> impl Iterator<Item = StyleRef<'a>> {
        let mut next = self.nodes[node].first;
        std::iter::from_fn(move || {
            let child = (next != NONE).then_some(next as usize)?;
            next = self.nodes[child].next;
            Some(self.style_of(child))
        })
    }

    pub(crate) fn size_in(&mut self, node: usize, room: Room) -> [f32; 2] {
        if self.nodes[node].has_rules {
            return self.arranged_size(node, room);
        }
        let grid = self.styles.grid;
        let known_height = match room.height {
            Extent::Exact(height) => grid.snap(height),
            _ => f32::NAN,
        };
        let available = match room.width {
            Extent::Exact(_) => None,
            Extent::AtMost(width) => Some(AvailableWidth::Definite(grid.snap(width))),
            Extent::Least => Some(AvailableWidth::MinContent),
            Extent::Free => Some(AvailableWidth::MaxContent),
        };
        let width = available.map_or(most_of(room.width), |available| {
            grid.points(self.content_width(node, available, known_height))
        });
        if let Extent::Exact(height) = room.height {
            return [width, height];
        }
        let height = grid.points(self.content_height(node, grid.snap(width)));
        [width, height.min(most_of(room.height))]
    }

    pub(crate) fn baseline_in(&mut self, node: usize, room: Room, size: [f32; 2]) -> Option<f32> {
        if self.nodes[node].has_rules {
            self.note_for(node, room);
            return self.ask(node, |rules, children| rules.baseline(room, size, children));
        }
        let grid = self.styles.grid;
        let is_definite = matches!(room.height, Extent::Exact(_));
        let pixels = size.map(|side| grid.round_half_up(side));
        Some(grid.points(self.baseline_of(node, pixels, is_definite)))
    }

    pub(crate) fn place_in(&mut self, node: usize, room: Room, frame: [f32; 4]) {
        let grid = self.styles.grid;
        let [x, y, width, height] = frame;
        let at = [x, y].map(|start| grid.round_half_up(start));
        let end = [x + width, y + height].map(|end| grid.round_half_up(end));
        let size = [end[0] - at[0], end[1] - at[1]];
        if self.nodes[node].has_rules {
            self.place_arranged(node, at, size, room);
        } else {
            let is_definite = matches!(room.height, Extent::Exact(_));
            self.place_node(node, at, size, is_definite);
        }
    }
}

impl Children<'_> {
    fn collapse_unplaced(&mut self) {
        for at in self.first..self.first + self.count {
            let kid = self.flow.arranged.kids[at];
            if !kid.is_placed {
                self.flow.collapse(kid.node as usize);
            }
        }
    }
}

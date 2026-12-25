//! What rules said of a node, and in which other rooms that is true as well.

use crate::arrange::{Extent, Room};
use crate::flow::Flow;
use crate::style::Axis;
use crate::tree::MeasureCache;

pub(super) const ANSWERS: usize = 2;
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
pub(super) struct Answers {
    pub(super) last: [Option<Answer>; ANSWERS],
    has_lost: bool,
    pub(super) placed: Option<Answer>,
    relies_on: Claims,
}

#[derive(Clone, Copy)]
pub(super) struct Answer {
    pub(super) room: Room,
    pub(super) size: [f32; 2],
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
    pub(super) fn keep(&mut self, answer: Answer) {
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

    pub(super) fn at(&mut self, place: usize) -> &mut Answers {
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

pub(super) fn most_of(extent: Extent) -> f32 {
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

impl Flow<'_> {
    fn are_true(&self, node: usize, claims: Claims) -> bool {
        if claims == Claims::default() {
            return true;
        }
        let (rules, inside) = (self.rules.of(node), self.rules.inside(node));
        let is_same_if_given = |axis| {
            !claims.has(Claims::is_same_if_given(axis))
                || rules.is_same_if_given(axis, self.styles.said_by(node), inside)
        };
        let wraps_content = |axis| {
            let has_most = axis == Axis::Horizontal && inside.has_most_in_flexbox;
            !claims.has(Claims::wraps_content(axis)) || rules.wraps_content() && !has_most
        };
        [Axis::Horizontal, Axis::Vertical]
            .into_iter()
            .all(|axis| is_same_if_given(axis) && wraps_content(axis))
    }

    pub(super) fn holds_in(&mut self, node: usize, answer: &Answer, room: Room) -> bool {
        let claims = answer.claims_in(room).filter(|_| keeps_answers());
        let claims = claims.filter(|claims| self.are_true(node, *claims));
        if let Some(claims) = claims {
            let answers = self.arranged.at(self.rules.place(node));
            answers.relies_on = answers.relies_on.and(claims);
        }
        claims.is_some()
    }

    pub(super) fn known_size(
        &mut self,
        node: usize,
        room: Room,
        newest: usize,
    ) -> Option<[f32; 2]> {
        let known = self.arranged.at(self.rules.place(node)).last;
        let mut known = known[..newest].iter().flatten();
        let answer = known.find(|answer| self.holds_in(node, answer, room));
        answer.map(|answer| answer.size)
    }

    // What was said last is asked last again, for the children are most often placed by it.
    pub(crate) fn is_arranged_the_same(&mut self, node: usize) -> bool {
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
}

//! What rules said of a node, and in which other rooms that is true as well.

use super::Intent;
use crate::arrange::{Extent, Room, Size};
use crate::flow::Flow;
use crate::style::Axis;
use crate::tree::MeasureCache;

const NEAR: f32 = 1.0 / 1024.0;

#[derive(Default)]
pub(crate) struct Arranged {
    answers: Vec<Answers>,
    pub(crate) notes: Vec<[f32; 4]>,
}

// The notes on the children are of the last answer. `placed` is the one for the room that the node is
// in, which may have got another size than that.
#[derive(Clone, Copy, Default)]
pub(crate) struct Answers {
    last: Option<Answer>,
    before: Option<Answer>,
    placed: Option<Answer>,
    has_lost: bool,
    relies_on: Claims,
}

#[derive(Clone, Copy)]
pub(super) struct Answer {
    pub(super) room: Room,
    pub(super) size: Size,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Claims(u8);

impl Claims {
    pub(super) const IS_AS_WIDE_AT_ANY_HEIGHT: Self = Self(1 << 4);
    const IS_SAME_IF_LOWER: Self = Self(1 << 5);

    fn is_same_if_given(axis: Axis) -> Self {
        Self(1 << axis as u8)
    }

    fn wraps_content(axis: Axis) -> Self {
        Self(1 << (2 + axis as u8))
    }

    fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

fn near(one: f32, other: f32) -> bool {
    (one - other).abs() < NEAR
}

impl Answer {
    fn claims_along(&self, axis: Axis, asked: Extent) -> Option<Claims> {
        let known = [self.room.width(), self.room.height()][axis as usize];
        let size = self.size.along(axis);
        match (known, asked) {
            _ if known == asked => Some(Claims::default()),
            (Extent::AtMost(known), Extent::AtMost(room)) => {
                let is_less = room <= known && size <= room + NEAR;
                is_less.then_some(match axis {
                    Axis::Horizontal => Claims::default(),
                    Axis::Vertical => Claims::IS_SAME_IF_LOWER,
                })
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
        if self.room == room {
            return Some(Claims::default());
        }
        let across = self.claims_along(Axis::Horizontal, room.width())?;
        let down = self.claims_along(Axis::Vertical, room.height())?;
        Some(across.and(down))
    }
}

impl Arranged {
    pub(crate) fn reach(&mut self, nodes: usize, places: usize) {
        self.notes.resize(nodes, [0.0; 4]);
        self.answers.resize(places, Answers::default());
    }

    pub(crate) fn truncate(&mut self, nodes: usize) {
        self.notes.truncate(nodes);
        self.notes.shrink_to_fit();
    }

    pub(super) fn keep(&mut self, place: usize, answer: Answer) {
        let answers = &mut self.answers[place];
        answers.has_lost |= answers.before.is_some();
        answers.before = answers.last;
        answers.last = Some(answer);
    }

    pub(super) fn placed(&self, place: usize) -> Option<Answer> {
        self.answers[place].placed
    }

    pub(super) fn note_placed(&mut self, place: usize, answer: Answer) {
        self.answers[place].placed = Some(answer);
    }

    pub(crate) fn forget(&mut self, place: usize) {
        if let Some(answers) = self.answers.get_mut(place) {
            *answers = Answers::default();
        }
    }

    pub(crate) fn lose(&mut self, place: usize) -> Answers {
        let Some(answers) = self.answers.get_mut(place) else {
            return Answers::default();
        };
        let now = Answers {
            placed: answers.placed,
            has_lost: true,
            ..Answers::default()
        };
        std::mem::replace(answers, now)
    }

    pub(crate) fn give_back_without_notes(&mut self, place: usize, answers: Answers) {
        self.answers[place] = Answers {
            last: None,
            before: answers.last.or(answers.before),
            has_lost: true,
            ..answers
        };
    }

    pub(crate) fn forget_all(&mut self) {
        self.answers.fill(Answers::default());
    }

    pub(crate) fn bytes(&self) -> usize {
        self.answers.capacity() * size_of::<Answers>()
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
    fn are_true(&self, node: usize, place: usize, claims: Claims) -> bool {
        if claims == Claims::default() {
            return true;
        }
        let (rules, own) = (self.rules.at(place), self.styles.said_by(node));
        let inside = self.rules.inside(node);
        let is_same_if_given = |axis| {
            !claims.has(Claims::is_same_if_given(axis)) || rules.is_same_if_given(axis, own, inside)
        };
        let wraps_content = |axis| {
            let has_other = match axis {
                Axis::Horizontal => inside.has_most_in_flexbox,
                Axis::Vertical => inside.has_width_by_height,
            };
            !claims.has(Claims::wraps_content(axis)) || rules.wraps_content() && !has_other
        };
        let is_as_wide = || {
            !(inside.has_fractions || inside.has_width_by_height)
                && rules.is_as_wide_at_any_height(own)
        };
        let mut axes = [Axis::Horizontal, Axis::Vertical].into_iter();
        axes.all(|axis| is_same_if_given(axis) && wraps_content(axis))
            && (!claims.has(Claims::IS_SAME_IF_LOWER) || !inside.has_width_by_height)
            && (!claims.has(Claims::IS_AS_WIDE_AT_ANY_HEIGHT) || is_as_wide())
    }

    pub(super) fn relies_on(&mut self, node: usize, place: usize, claims: Claims) -> bool {
        let are_true = keeps_answers() && self.are_true(node, place, claims);
        if are_true {
            let answers = &mut self.arranged.answers[place];
            answers.relies_on = answers.relies_on.and(claims);
        }
        are_true
    }

    pub(super) fn holds_in(
        &mut self,
        node: usize,
        place: usize,
        answer: Answer,
        room: Room,
    ) -> bool {
        let claims = answer.claims_in(room);
        claims.is_some_and(|claims| self.relies_on(node, place, claims))
    }

    pub(super) fn noted_size(&mut self, node: usize, place: usize, room: Room) -> Option<Size> {
        let last = self.arranged.answers[place].last?;
        self.holds_in(node, place, last, room).then_some(last.size)
    }

    pub(super) fn known_size(&mut self, node: usize, place: usize, room: Room) -> Option<Size> {
        self.noted_size(node, place, room).or_else(|| {
            let before = self.arranged.answers[place].before?;
            let holds = self.holds_in(node, place, before, room);
            holds.then_some(before.size)
        })
    }

    // What was said last is asked last again, for the children are most often placed by it.
    pub(crate) fn is_arranged_the_same(&mut self, node: usize) -> bool {
        let place = self.rules.place(node);
        let known = std::mem::take(&mut self.arranged.answers[place]);
        self.nodes[node].answers = MeasureCache::NONE;
        let is_hidden = self.styles.common(node).hidden;
        if known.has_lost || is_hidden || !self.are_true(node, place, known.relies_on) {
            return false;
        }
        self.arranged.answers[place] = Answers {
            placed: known.placed,
            relies_on: known.relies_on,
            ..Answers::default()
        };
        let mut answers = [known.before, known.last].into_iter().flatten();
        answers.all(|answer| {
            let is_in_it = (known.placed).is_some_and(|placed| placed.room == answer.room);
            let intent = if is_in_it {
                Intent::LayOut
            } else {
                Intent::Measure
            };
            self.arranged_size(node, answer.room, intent) == answer.size
        })
    }
}

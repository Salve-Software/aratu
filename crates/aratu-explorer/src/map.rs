//! The screens that were seen, a short way to each, and what was not tried there yet.

use std::collections::BTreeMap;

use crate::choices::{Choice, Kind};
use crate::random::Random;
use crate::session::Way;
use crate::shape::{Line, Shape};

const COST_OF_A_STEP: f32 = 0.1;
const MOST_FOR_THE_WAY: f32 = 1.5;
const COST_OF_REPEATING: f32 = 5.0;
const COST_OF_A_RANK: f32 = 0.05;
const COST_OF_A_VARIANT: f32 = 1.0;
const WORTH_OF_A_VARIANT: f32 = 0.2;
const COST_OF_LOSING_WHAT_IS_USED: f32 = 0.5;
const JITTER: f32 = 0.5;
const MOST_ALIKE: usize = 40;

#[derive(Debug)]
struct Candidate {
    choice: Choice,
    id: u64,
    record: usize,
    way: Way,
    jitter: f32,
    is_taken: bool,
}

// A screen, reached from another one or from the start. What is done on it may do something else after
// another screen.
#[derive(Debug)]
struct Seen {
    shape: usize,
    is_new: bool,
    is_variant: bool,
    candidates: Vec<Candidate>,
}

// What the same kind of thing led to before, at the same line of code.
#[derive(Clone, Copy, Debug, Default)]
struct Record {
    tries: u32,
    novelty: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Novelty {
    #[default]
    Nothing,
    Variant,
    Part,
}

#[derive(Debug, Default)]
pub(crate) struct Map {
    pub(crate) uses_network: bool,
    pub(crate) has_new: bool,
    places: Vec<Seen>,
    parts: Shape,
    shapes: BTreeMap<Shape, usize>,
    by_shape_and_last: BTreeMap<(usize, Option<usize>), usize>,
    records: Vec<Record>,
    by_line: BTreeMap<(Kind, Line, usize), usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct Arrival {
    pub(crate) novelty: Novelty,
    place: usize,
    offered: Vec<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct Goal {
    pub(crate) choice: Choice,
    pub(crate) way: Way,
    pub(crate) is_here: bool,
    pub(crate) shape: usize,
}

fn cost_of(kind: Kind) -> f32 {
    match kind {
        Kind::Fill | Kind::Tap => 0.0,
        Kind::Scroll | Kind::Act => 0.5,
        Kind::Submit | Kind::Write => 1.0,
        Kind::Back | Kind::Gesture => 1.5,
        Kind::Wait | Kind::End => 2.5,
        Kind::LoseNetwork => 3.0,
        Kind::LeaveAndReturn => 4.0,
    }
}

impl Record {
    fn worth(self) -> f32 {
        (self.novelty + 1.0) / (self.tries + 1) as f32
    }

    fn cost(self) -> f32 {
        COST_OF_REPEATING * (1.0 - self.worth())
    }
}

impl Map {
    pub(crate) fn len(&self) -> usize {
        self.shapes.len()
    }

    fn record_of(&mut self, choice: &Choice) -> usize {
        let key = (choice.kind, choice.line, choice.rank);
        *self.by_line.entry(key).or_insert_with(|| {
            self.records.push(Record::default());
            self.records.len() - 1
        })
    }

    pub(crate) fn arrive(
        &mut self,
        (shape, from): (Shape, Option<usize>),
        choices: Vec<Choice>,
        way: &Way,
        random: &mut Random,
    ) -> Arrival {
        let known = self.shapes.get(&shape).copied();
        let novelty = match known {
            Some(_) => Novelty::Nothing,
            None if shape.is_subset(&self.parts) => Novelty::Variant,
            None => Novelty::Part,
        };
        let shape = known.unwrap_or_else(|| {
            self.parts.extend(shape.iter().copied());
            self.shapes.insert(shape, self.shapes.len());
            self.shapes.len() - 1
        });
        let last = self.places.len();
        let place = *self.by_shape_and_last.entry((shape, from)).or_insert(last);
        if place == last {
            self.places.push(Seen {
                shape,
                is_new: known.is_none(),
                is_variant: novelty != Novelty::Part,
                candidates: Vec::new(),
            });
        }
        let offers = choices
            .into_iter()
            .filter_map(|choice| self.offer(place, choice, way, random));
        let offered = offers.collect();
        Arrival {
            novelty,
            place,
            offered,
        }
    }

    fn offer(
        &mut self,
        place: usize,
        choice: Choice,
        way: &Way,
        random: &mut Random,
    ) -> Option<usize> {
        let (id, record) = (choice.id(), self.record_of(&choice));
        let candidates = &mut self.places[place].candidates;
        if let Some(at) = candidates.iter().position(|candidate| candidate.id == id) {
            if way.steps.len() < candidates[at].way.steps.len() {
                candidates[at].way = way.clone();
            }
            return Some(at);
        }
        let alike = candidates
            .iter()
            .filter(|candidate| candidate.record == record);
        if alike.count() >= MOST_ALIKE {
            return None;
        }
        candidates.push(Candidate {
            choice,
            id,
            record,
            way: way.clone(),
            jitter: JITTER * random.part(),
            is_taken: false,
        });
        Some(candidates.len() - 1)
    }

    pub(crate) fn next(&mut self, here: Option<&Arrival>) -> Option<Goal> {
        let costs: Vec<f32> = self.records.iter().map(|record| record.cost()).collect();
        self.has_new = false;
        let mut best: Option<(f32, usize, usize, bool)> = None;
        for (number, place) in self.places.iter().enumerate() {
            let offered = here.filter(|here| here.place == number);
            let variant = if place.is_variant {
                COST_OF_A_VARIANT
            } else {
                0.0
            };
            for (at, candidate) in place.candidates.iter().enumerate() {
                if candidate.is_taken {
                    continue;
                }
                self.has_new |= place.is_new;
                let is_here = offered.is_some_and(|here| here.offered.contains(&at));
                let steps = if is_here {
                    0
                } else {
                    candidate.way.steps.len() + 1
                };
                let way = (COST_OF_A_STEP * steps as f32).min(MOST_FOR_THE_WAY);
                let kind = match candidate.choice.kind {
                    Kind::LoseNetwork if self.uses_network => COST_OF_LOSING_WHAT_IS_USED,
                    kind => cost_of(kind),
                };
                let rank = COST_OF_A_RANK * candidate.choice.rank as f32;
                let cost = kind + rank + candidate.jitter + costs[candidate.record] + way + variant;
                if best.is_none_or(|(least, ..)| cost < least) {
                    best = Some((cost, number, at, is_here));
                }
            }
        }
        best.map(|(_, place, candidate, is_here)| self.take(place, candidate, is_here))
    }

    pub(crate) fn pick_at_random(
        &mut self,
        here: Option<&Arrival>,
        random: &mut Random,
    ) -> Option<Goal> {
        let worths: Vec<f32> = self.records.iter().map(|record| record.worth()).collect();
        let weight = |candidate: &Candidate| {
            worths[candidate.record] / (1.0 + cost_of(candidate.choice.kind)).powi(2)
        };
        if let Some(Arrival { place, offered, .. }) = here {
            let candidates = &self.places[*place].candidates;
            let weights: Vec<f32> = offered.iter().map(|at| weight(&candidates[*at])).collect();
            if let Some(at) = random.weighted(&weights) {
                return Some(self.take(*place, offered[at], true));
            }
        }
        let place = random.weighted(&vec![1.0; self.places.len()])?;
        let weights: Vec<f32> = self.places[place].candidates.iter().map(weight).collect();
        let candidate = random.weighted(&weights)?;
        Some(self.take(place, candidate, false))
    }

    fn take(&mut self, place: usize, candidate: usize, is_here: bool) -> Goal {
        let Seen {
            shape, candidates, ..
        } = &mut self.places[place];
        let candidate = &mut candidates[candidate];
        candidate.is_taken = true;
        Goal {
            choice: candidate.choice.clone(),
            way: candidate.way.clone(),
            is_here,
            shape: *shape,
        }
    }

    pub(crate) fn note(&mut self, choice: &Choice, novelty: Novelty) {
        let record = self.record_of(choice);
        self.records[record].tries += 1;
        self.records[record].novelty += match novelty {
            Novelty::Nothing => 0.0,
            Novelty::Variant => WORTH_OF_A_VARIANT,
            Novelty::Part => 1.0,
        };
    }
}

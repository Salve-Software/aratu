//! Animations for a user who asked for less motion. What moves something is where it goes at once, as a
//! change that is over; what fades, tells the time or goes on from a finger takes its time.

use std::time::Instant;

use aratu_reactive::{Signal, batch};

use super::control::End;
use super::{Hold, Motion, NEWEST, RUNNING, Running, Trajectory, WhenOver};
use crate::clock;
use crate::element::source::Source;
use crate::host::less_motion::{Shown, shown_by};

const SECONDS_THAT_TELL_TIME: f32 = 1.0;
// More than these, each begun by the end of another, are a loop. It rests where it began if it has up
// to six parts.
const MOST_AT_ONCE: usize = 720;

pub(crate) const PLACES: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Plays,
    PlaysUnseen,
    PlaysWithoutBounce,
    Rests,
    IsThere,
}

impl Running {
    pub(super) fn go_on(&mut self, now: Instant) {
        (self.hold, self.is_judged) = (Hold::No, false);
        self.updated_at = now;
    }

    fn places(&self) -> [f32; PLACES] {
        let Trajectory { from, to, .. } = self.course;
        std::array::from_fn(|at| from + (to - from) * at as f32 / (PLACES - 1) as f32)
    }

    fn verdict(&self, shown: Shown) -> Verdict {
        let tells_time = |seconds: f32| seconds >= SECONDS_THAT_TELL_TIME;
        match (shown, self.course.motion) {
            _ if self.is_essential => Verdict::Plays,
            (Shown::Nothing, _) => Verdict::PlaysUnseen,
            (Shown::Fades, _) => Verdict::Plays,
            (Shown::Moves, Motion::Loop { .. }) => Verdict::Rests,
            (_, Motion::Loop { .. }) => Verdict::Plays,
            _ if self.is_thrown => Verdict::PlaysWithoutBounce,
            (_, Motion::Timed { seconds, .. } | Motion::Ease { seconds })
                if tells_time(seconds) =>
            {
                Verdict::Plays
            }
            _ => Verdict::IsThere,
        }
    }

    fn follow_verdict(&mut self, verdict: Verdict) -> Option<End> {
        self.is_judged = verdict != Verdict::PlaysUnseen;
        match verdict {
            Verdict::Plays | Verdict::PlaysUnseen => {}
            Verdict::PlaysWithoutBounce => self.lose_its_bounce(),
            Verdict::Rests => {
                self.hold = Hold::Rests;
                self.elapsed = 0.0;
                self.jump_to(self.course.from);
            }
            Verdict::IsThere => {
                let is_followed = self.jump_to(self.course.to);
                return Some(if is_followed {
                    End::Finished
                } else {
                    End::Interrupted
                });
            }
        }
        None
    }

    fn jump_to(&mut self, value: f32) -> bool {
        let is_followed = self.is_followed();
        if is_followed && self.written != value {
            self.signal.set(value);
        }
        self.written = value;
        is_followed
    }

    fn lose_its_bounce(&mut self) {
        if let Motion::Spring { model, velocity } = &mut self.course.motion {
            (*model, *velocity) = (model.without_bounce(), self.velocity);
            (self.course.from, self.elapsed) = (self.written, 0.0);
        }
    }
}

type New = (u64, Signal<f32>, [f32; PLACES]);

fn begun_after(number: u64) -> Vec<New> {
    let is_new = |running: &&Running| {
        !running.is_judged && running.number > number && running.hold == Hold::No
    };
    RUNNING.with_borrow(|all| {
        let new = all.iter().filter(is_new);
        new.map(|running| (running.number, running.signal, running.places()))
            .collect()
    })
}

// Returns what to tell of those that are over.
fn follow_verdicts(shown: &[(u64, Shown)], is_loop: bool) -> Vec<(Option<WhenOver>, End)> {
    let mut over = Vec::new();
    batch(|| {
        RUNNING.with_borrow_mut(|all| {
            all.retain_mut(|running| {
                let shown = shown.iter().find(|(number, _)| *number == running.number);
                let Some((_, shown)) = shown else {
                    return true;
                };
                let end = match running.verdict(*shown) {
                    Verdict::IsThere if is_loop => {
                        (running.hold, running.is_judged) = (Hold::Rests, true);
                        None
                    }
                    verdict => running.follow_verdict(verdict),
                };
                over.extend(end.map(|end| (running.when_over.take(), end)));
                end.is_none()
            });
        });
    });
    over
}

pub(crate) fn judge() {
    let mut judged = 0;
    for round in 0.. {
        let new = begun_after(judged);
        if new.is_empty() {
            return;
        }
        judged = NEWEST.get();
        let shown = new.into_iter();
        let shown: Vec<_> = shown
            .map(|(number, signal, places)| (number, shown_by(signal, places)))
            .collect();
        for (when_over, end) in follow_verdicts(&shown, round >= MOST_AT_ONCE) {
            if let Some(when_over) = when_over {
                when_over(end);
            }
        }
    }
}

pub(crate) fn unknown_loops() -> Vec<Source> {
    let going_on = |running: &&Running| {
        running.course.repeats() && running.hold == Hold::No && !running.is_essential
    };
    let loops: Vec<_> = RUNNING.with_borrow(|all| {
        let loops = all.iter().filter(going_on);
        let loops = loops.map(|running| (running.signal, running.places(), running.source));
        loops.collect()
    });
    let mut loops = loops.into_iter();
    let is_unknown = |(signal, places, _): &(_, _, _)| shown_by(*signal, *places) == Shown::Unknown;
    let unknown = loops.by_ref().filter(is_unknown);
    unknown.map(|(_, _, source)| source).collect()
}

pub(crate) fn judge_again() {
    let now = clock::now();
    RUNNING.with_borrow_mut(|all| {
        for running in all {
            if running.hold == Hold::Rests {
                running.go_on(now);
            }
            running.is_judged = false;
        }
    });
}

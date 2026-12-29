//! How far ahead the way of what moves is worked out, and when a loop alone starts again.

use std::time::{Duration, Instant};

use aratu_reactive::untrack;
use aratu_scene::{Placement, Track};

use super::{BAKE_STEP, Course, MAX_BAKED_STEPS};
use crate::animation::Trajectory;

pub(super) const SPAN_OF_LOOPS: Duration = Duration::from_hours(1);
const MIN_LOOP_STEPS: u32 = 120;
const STEPS_OF_A_LONG_TURN: u32 = 240;
const PACE_OF_A_LONG_TURN: u32 = 2;
const UNSEEN_PART_OF_A_STEP: f64 = 0.1;
const MOMENT: f64 = 1e-6;

// Of loops alone it is one turn, from where the first of them starts again on. So the last step is the
// end of that loop, and not a place on the way back from there. A long loop that is alone, which jumps
// nowhere else, takes steps of twice the length.
#[derive(Clone, Copy)]
pub(super) struct Plan {
    pub(super) last_step: u32,
    next_turn: Option<f64>,
    pace: u32,
}

impl Plan {
    pub(super) fn until(last_step: u32) -> Self {
        Self {
            last_step,
            next_turn: None,
            pace: 1,
        }
    }

    pub(super) fn of_loops(courses: &[Course]) -> Option<Self> {
        let steps = steps_of_a_turn(courses)?;
        let is_long = steps > STEPS_OF_A_LONG_TURN && steps.is_multiple_of(PACE_OF_A_LONG_TURN);
        let pace = if is_long && courses.len() == 1 {
            PACE_OF_A_LONG_TURN
        } else {
            1
        };
        let last_step = steps / pace;
        (last_step <= MAX_BAKED_STEPS).then_some(())?;
        let (_, first, elapsed) = courses.first()?;
        let turn = first.seconds_of_a_turn()?;
        Some(Self {
            last_step,
            next_turn: Some(turn - elapsed % turn),
            pace,
        })
    }

    pub(super) fn repeats(self) -> bool {
        self.next_turn.is_some()
    }

    pub(super) fn seconds_until(self, step: u32) -> f64 {
        let Some(next_turn) = self.next_turn else {
            return seconds_after(step);
        };
        let seconds = next_turn + seconds_after(step * self.pace);
        if step == 0 {
            seconds + MOMENT
        } else if step == self.last_step {
            seconds - MOMENT
        } else {
            seconds
        }
    }

    pub(super) fn look_ahead(self, courses: &[Course], mut goes_on: impl FnMut(u32) -> bool) {
        let mut steps = 0..=self.last_step;
        keeping_values(courses, || {
            steps.all(|step| {
                let later = self.seconds_until(step);
                for (signal, trajectory, elapsed) in courses {
                    signal.set_untracked(trajectory.sample(elapsed + later).value);
                }
                untrack(|| goes_on(step))
            })
        });
    }

    pub(super) fn track(self, now: Instant, places: &[Placement]) -> Track {
        let Some(next_turn) = self.next_turn else {
            return Track::new(now, BAKE_STEP, places);
        };
        let left = Duration::from_secs_f64(next_turn);
        let step = BAKE_STEP * self.pace;
        let gone = (step * self.last_step).saturating_sub(left);
        let start = now.checked_sub(gone).unwrap_or(now);
        Track::repeating(start, step, places)
    }
}

pub(super) fn keeping_values<R>(courses: &[Course], look_ahead: impl FnOnce() -> R) -> R {
    let values = courses.iter().map(|(signal, ..)| signal.get_untracked());
    let values: Vec<f32> = values.collect();
    let seen = look_ahead();
    for ((signal, ..), value) in courses.iter().zip(values) {
        signal.set_untracked(value);
    }
    seen
}

pub(super) fn steps_to_play(courses: &[Course], is_scrolling: bool) -> u32 {
    let mut all = courses.iter().map(|(_, trajectory, _)| trajectory);
    let first = if all.clone().all(Trajectory::repeats) && !is_scrolling {
        MAX_BAKED_STEPS - 1
    } else if all.any(Trajectory::repeats) {
        MIN_LOOP_STEPS
    } else {
        1
    };
    let is_over = |step: &u32| {
        courses.iter().all(|(_, trajectory, elapsed)| {
            let later = elapsed + seconds_after(*step);
            trajectory.repeats() || trajectory.sample(later).is_over
        })
    };
    let mut steps = first..MAX_BAKED_STEPS;
    steps.find(is_over).unwrap_or(MAX_BAKED_STEPS - 1)
}

// After which all are where they were. They may not have strayed from the clock before the app wakes.
fn steps_of_a_turn(courses: &[Course]) -> Option<u32> {
    let steps_asleep = SPAN_OF_LOOPS.as_secs_f64() / BAKE_STEP.as_secs_f64();
    courses.iter().try_fold(1, |all, (_, trajectory, _)| {
        let steps = trajectory.seconds_of_a_turn()? / BAKE_STEP.as_secs_f64();
        let whole = steps.round();
        let strayed = (steps - whole).abs() * steps_asleep / whole;
        if whole < 1.0 || strayed > UNSEEN_PART_OF_A_STEP {
            return None;
        }
        let most = MAX_BAKED_STEPS * PACE_OF_A_LONG_TURN;
        let mut together = (1..=most / all).map(|times| times * all);
        together.find(|steps| steps.is_multiple_of(whole as u32))
    })
}

pub(super) fn seconds_after(step: u32) -> f64 {
    f64::from(step) * BAKE_STEP.as_secs_f64()
}

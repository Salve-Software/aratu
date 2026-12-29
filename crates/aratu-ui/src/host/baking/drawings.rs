//! What is drawn anew by a signal that also moves something. Tracks play for as long as the drawing stays
//! as it is, and from then on both follow the frames, in step.

use std::rc::{Rc, Weak};

use aratu_reactive::{Effect, untrack};

use super::plan::seconds_after;
use super::{Course, MAX_BAKED_STEPS};
use crate::host::bindings::{DRAWS, only_draws};
use crate::host::read;

const FEWEST_STEPS_ASLEEP: u32 = 60;
pub(super) const NEVER_DRAWN: u32 = u32::MAX;

pub(super) struct Watched {
    pub(super) effect: Effect,
    pub(super) is_alike: Weak<dyn Fn() -> bool>,
}

impl Watched {
    pub(super) fn is_alive(&self) -> bool {
        self.is_alike.strong_count() > 0
    }
}

fn drawings_of(courses: &[Course]) -> Vec<Rc<dyn Fn() -> bool>> {
    let readers = courses.iter().filter_map(|(signal, ..)| signal.readers());
    let drawing = readers.flatten().filter(|reader| reader.mark() == DRAWS);
    let drawing: Vec<Effect> = drawing.collect();
    if drawing.is_empty() {
        return Vec::new();
    }
    read(|host| {
        let known = host.motions.drawings.iter();
        let own = known.filter(|known| drawing.contains(&known.effect));
        own.filter_map(|known| known.is_alike.upgrade()).collect()
    })
}

fn steps_while_alike(courses: &[Course], drawings: &[Rc<dyn Fn() -> bool>]) -> u32 {
    let now = courses.iter().map(|(signal, ..)| signal.get_untracked());
    let now: Vec<f32> = now.collect();
    let is_alike = |step: &u32| {
        for (signal, trajectory, elapsed) in courses {
            let then = trajectory.sample(elapsed + seconds_after(*step));
            signal.set_untracked(then.value);
        }
        untrack(|| drawings.iter().all(|is_alike| is_alike()))
    };
    let steps = (0..MAX_BAKED_STEPS).take_while(is_alike).count();
    for ((signal, ..), value) in courses.iter().zip(now) {
        signal.set_untracked(value);
    }
    steps as u32
}

// Returns the step at which something is drawn anew, or `None` if the frames have to go on.
pub(super) fn leave_out_what_draws(courses: &mut Vec<Course>) -> Option<u32> {
    let drawings = drawings_of(courses);
    if drawings.is_empty() {
        return Some(NEVER_DRAWN);
    }
    let steps = steps_while_alike(courses, &drawings);
    if steps >= FEWEST_STEPS_ASLEEP {
        return Some(steps);
    }
    courses.retain(|(signal, ..)| !only_draws(*signal));
    drawings_of(courses).is_empty().then_some(NEVER_DRAWN)
}

//! Where a scroll comes to rest: anywhere, at each page, or at each card of a shelf.

use std::cell::Cell;
use std::rc::Rc;

pub(super) const LEAST_SPEED: f32 = 300.0;
// As far as with the `fast` rate of a `UIScrollView`.
const SECONDS_OF_A_THROW: f32 = 0.1;

#[derive(Clone, Default)]
pub(crate) enum Stops {
    #[default]
    Anywhere,
    AtPages,
    Every(Rc<Cell<f32>>),
}

impl Stops {
    pub(super) fn are_any(&self) -> bool {
        !matches!(self, Self::Anywhere)
    }

    pub(super) fn are_pages(&self) -> bool {
        matches!(self, Self::AtPages)
    }

    pub(super) fn step_in(&self, view: f32) -> Option<f32> {
        let step = match self {
            Self::Anywhere => return None,
            Self::AtPages => view,
            Self::Every(step) => step.get(),
        };
        Some(step).filter(|step| *step > 0.0)
    }

    // Both places are in steps from the start. A throw goes one on at least, and by pages no more.
    pub(super) fn after(&self, at: f64, speed: f32, step: f32) -> f64 {
        if speed.abs() < LEAST_SPEED {
            return at.round();
        }
        let thrown = if self.are_pages() {
            0.0
        } else {
            speed * SECONDS_OF_A_THROW / step
        };
        let rest = (at + f64::from(thrown)).round();
        if speed > 0.0 {
            rest.max(at.floor() + 1.0)
        } else {
            rest.min(at.ceil() - 1.0)
        }
    }
}

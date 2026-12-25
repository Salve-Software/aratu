//! How a signal goes from a value to another.

use crate::{Curve, Spring};

/// A spring, or a time and the curve along which it passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    Spring(Spring),
    Timed { seconds: f32, curve: Curve },
}

impl From<Spring> for Pace {
    fn from(model: Spring) -> Self {
        Self::Spring(model)
    }
}

impl From<(f32, Curve)> for Pace {
    fn from((seconds, curve): (f32, Curve)) -> Self {
        Self::Timed { seconds, curve }
    }
}

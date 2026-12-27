//! How a signal goes from a value to another.

use std::time::Duration;

use crate::{Curve, Spring};

/// A spring, a time in which it slows down to the end, or a time and the curve along which it passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    Spring(Spring),
    Eased { seconds: f32 },
    Timed { seconds: f32, curve: Curve },
}

/// What tells how fast: seconds, a `Duration`, seconds and a `Curve`, or a `Spring`.
#[diagnostic::on_unimplemented(
    message = "an animation takes seconds, as `0.3`, seconds and a curve, `(0.3, Curve::EASE_OUT)`, \
               or a `Spring`",
    label = "300 milliseconds are `0.3`"
)]
pub trait IntoPace {
    #[doc(hidden)]
    fn into_pace(self) -> Pace;
}

impl IntoPace for Pace {
    fn into_pace(self) -> Pace {
        self
    }
}

impl IntoPace for Spring {
    fn into_pace(self) -> Pace {
        Pace::Spring(self)
    }
}

impl IntoPace for f32 {
    fn into_pace(self) -> Pace {
        Pace::Eased { seconds: self }
    }
}

impl IntoPace for Duration {
    fn into_pace(self) -> Pace {
        self.as_secs_f32().into_pace()
    }
}

impl IntoPace for (f32, Curve) {
    fn into_pace(self) -> Pace {
        let (seconds, curve) = self;
        Pace::Timed { seconds, curve }
    }
}

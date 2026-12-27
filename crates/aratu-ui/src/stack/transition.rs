//! How the screens of a stack change, and what each one looks like on the way.

use crate::{Curve, Spring, Transition};

/// How a screen of a `Stack` takes the place of another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StackTransition {
    pub(super) ahead: Transition,
    pub(super) covered: Transition,
    pub(super) shade: f32,
    pub(super) enters_in_front: bool,
    pub(super) pace: Pace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pace {
    Spring(Spring),
    Timed { enter: Timing, exit: Timing },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Timing {
    seconds: f32,
    curve: Curve,
}

// How the change that is on its way began. If it is interrupted it goes back as it came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Opening,
    Closing,
    Dragged,
}

const DEFAULT_SPRING: Spring = Spring::new(3.0, 1.0);

impl Timing {
    fn new(seconds: f32, curve: Curve) -> Self {
        assert!(
            seconds.is_finite() && seconds >= 0.0,
            "a screen takes a time that is finite and not negative"
        );
        Self { seconds, curve }
    }

    fn done(self, part: f32, longest: f32) -> f32 {
        if part <= 0.0 || part >= 1.0 {
            return part;
        }
        self.curve.at(part * longest / self.seconds)
    }
}

impl Pace {
    pub(super) fn seconds(&self) -> Option<f32> {
        match *self {
            Self::Timed { enter, exit } => Some(enter.seconds.max(exit.seconds)),
            Self::Spring(_) => None,
        }
    }

    pub(super) fn spring(&self) -> Spring {
        match *self {
            Self::Spring(model) => model,
            Self::Timed { .. } => DEFAULT_SPRING,
        }
    }

    // For both, `part` is of the way from the screen below to the one above.
    pub(super) fn part_arrived(&self, way: Way, part: f32) -> f32 {
        let longest = self.seconds().unwrap_or_default();
        match (*self, way) {
            (Self::Timed { enter, .. }, Way::Opening) => enter.done(part, longest),
            (Self::Timed { exit, .. }, Way::Closing) => 1.0 - exit.done(1.0 - part, longest),
            _ => part,
        }
    }

    pub(super) fn part_covered(&self, way: Way, part: f32) -> f32 {
        let longest = self.seconds().unwrap_or_default();
        match (*self, way) {
            (Self::Timed { exit, .. }, Way::Opening) => exit.done(part, longest),
            (Self::Timed { enter, .. }, Way::Closing) => 1.0 - enter.done(1.0 - part, longest),
            _ => part,
        }
    }
}

impl Default for StackTransition {
    fn default() -> Self {
        Self::slide()
    }
}

impl StackTransition {
    /// `ahead` is the look of a screen before it opens and after it closes, and `covered` its look
    /// under another. Only what they do to opacity, scale and place counts.
    pub fn new(ahead: Transition, covered: Transition) -> Self {
        Self {
            ahead,
            covered,
            shade: 0.0,
            enters_in_front: false,
            pace: Pace::Spring(DEFAULT_SPRING),
        }
    }

    /// Slides a screen over the one below, which moves aside and darkens. This is the default.
    pub fn slide() -> Self {
        let ahead = Transition::still().slide([1.0, 0.0]);
        let covered = Transition::still().slide([-0.3, 0.0]);
        Self::new(ahead, covered).shade(0.12)
    }

    /// Fades a screen in over the one below.
    pub fn fade() -> Self {
        Self::new(Transition::fade(), Transition::still())
    }

    /// Darkens the screen below by up to `opacity`, from 0 to 1.
    pub fn shade(mut self, opacity: f32) -> Self {
        self.shade = opacity;
        self
    }

    /// Sets the spring that moves the screens.
    pub fn spring(mut self, model: Spring) -> Self {
        self.pace = Pace::Spring(model);
        self
    }

    /// Sets the time and the curve of the screen that comes, in place of the spring. The one that
    /// goes has the same unless `exit` sets its own.
    pub fn enter(mut self, seconds: f32, curve: Curve) -> Self {
        let enter = Timing::new(seconds, curve);
        let exit = match self.pace {
            Pace::Timed { exit, .. } => exit,
            Pace::Spring(_) => enter,
        };
        self.pace = Pace::Timed { enter, exit };
        self
    }

    /// Sets the time and the curve of the screen that goes, in place of the spring. The one that
    /// comes has the same unless `enter` sets its own.
    pub fn exit(mut self, seconds: f32, curve: Curve) -> Self {
        let exit = Timing::new(seconds, curve);
        let enter = match self.pace {
            Pace::Timed { enter, .. } => enter,
            Pace::Spring(_) => exit,
        };
        self.pace = Pace::Timed { enter, exit };
        self
    }

    /// Draws the screen that comes over the one that goes also on the way back, where it can be
    /// touched at once.
    pub fn enters_in_front(mut self) -> Self {
        self.enters_in_front = true;
        self
    }

    pub(super) fn is_essential(&self) -> bool {
        self.ahead.is_essential() || self.covered.is_essential()
    }

    pub(super) fn moves(&self) -> bool {
        self.ahead.moves() || self.covered.moves()
    }

    pub(super) fn depends_on_way(&self) -> bool {
        self.enters_in_front || matches!(self.pace, Pace::Timed { .. })
    }
}

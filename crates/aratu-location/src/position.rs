//! Where the phone was at a moment, and what is good enough to go by.

use std::time::Duration;

use aratu_ui::Moment;
use serde::{Deserialize, Serialize};

use crate::Place;

const EXACT_METERS: f64 = 20.0;
const EXACT_AGE: Duration = Duration::from_secs(10);
const ROUGH_METERS: f64 = 5_000.0;
const ROUGH_AGE: Duration = Duration::from_mins(10);
const MOST_TIMES: f64 = 1_000_000.0;

/// How exact a place has to be. What is more exact takes longer to find, and more of the battery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accuracy {
    /// The part of the town, as for the weather or the shops around.
    Rough,
    /// The side of the street, as for a map or a run.
    Exact,
}

impl Accuracy {
    pub(crate) fn is_recent(self, position: &Position) -> bool {
        let longest = match self {
            Self::Rough => ROUGH_AGE,
            Self::Exact => EXACT_AGE,
        };
        position.time.elapsed() <= longest
    }

    // How long to wait for a better one: a second more for each time that it is twice as far off.
    pub(crate) fn patience_with(self, position: &Position) -> Duration {
        let meters = match self {
            Self::Rough => ROUGH_METERS,
            Self::Exact => EXACT_METERS,
        };
        let times = (position.accuracy / meters).clamp(1.0, MOST_TIMES);
        Duration::from_secs_f64(times.log2())
    }
}

/// Where the phone was at a moment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub place: Place,
    /// How many meters it may be off.
    pub accuracy: f64,
    /// In meters above the sea.
    pub altitude: Option<f64>,
    /// In meters per second.
    pub speed: Option<f64>,
    /// Where it was going, in degrees: 0 is north and 90 is east.
    pub course: Option<f64>,
    pub time: Moment,
}

impl Position {
    /// A position of now that is 5 meters off, for tests.
    pub fn at(place: Place) -> Self {
        Self {
            place,
            accuracy: 5.0,
            altitude: None,
            speed: None,
            course: None,
            time: Moment::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(accuracy: f64) -> Position {
        Position {
            accuracy,
            ..Position::at(Place::new(-27.5954, -48.5480))
        }
    }

    #[test]
    fn what_is_far_off_is_waited_with_longer() {
        let seconds = |accuracy: Accuracy, meters: f64| {
            accuracy
                .patience_with(&position(meters))
                .as_secs_f64()
                .round()
        };
        assert_eq!(seconds(Accuracy::Exact, 8.0), 0.0);
        assert_eq!(seconds(Accuracy::Exact, 80.0), 2.0);
        assert_eq!(seconds(Accuracy::Exact, 1_280.0), 6.0);
        assert_eq!(seconds(Accuracy::Rough, 1_280.0), 0.0);
        assert_eq!(seconds(Accuracy::Rough, 20_000.0), 2.0);
        assert!(seconds(Accuracy::Exact, f64::INFINITY) < 30.0);
    }

    #[test]
    fn a_rough_position_may_be_older() {
        let old = Position {
            time: Moment::now() - Duration::from_mins(3),
            ..position(5.0)
        };
        let is_recent = |accuracy: Accuracy| accuracy.is_recent(&old);
        assert_eq!(
            [Accuracy::Rough, Accuracy::Exact].map(is_recent),
            [true, false]
        );
    }

    #[test]
    fn a_position_is_kept_on_the_disk() {
        let here = position(5.0);
        let kept = serde_json::to_string(&here).expect("a text");
        let back: Position = serde_json::from_str(&kept).expect("a position");
        assert_eq!(back.place, here.place);
    }
}

//! What goes on and on for a user who asked for less motion, though the app has not said that it has to.

use aratu_ui::{Rect, is_of_app};

use crate::finding::{Finding, Place, Rule};
use crate::screen::Screen;

const HELP: &str = "begin it only while `prefers_reduced_motion()` is false and show the canvas as it \
                    is at rest, or say `.essential()` on the `repeat`, for a game and what tells how a \
                    thing goes";

pub(crate) fn judge(screen: &Screen, findings: &mut Vec<Finding>) {
    let loops = screen.loops.iter().filter(|place| is_of_app(place.file()));
    findings.extend(loops.map(|place| {
        Finding {
            rule: Rule::NeverStill,
            problem:
                "this `repeat` goes on for a user who asked for less motion, and a `canvas` or an \
                  `effect` reads it"
                    .into(),
            help: HELP.into(),
            frame: Rect::default(),
            place: Some(Place::from(*place)),
        }
    }));
}

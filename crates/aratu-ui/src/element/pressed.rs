//! How an element shows that a finger is on it.

use aratu_reactive::signal;

use super::Element;
use super::props::Prop;
use crate::animation::animate;
use crate::animation::control::animate_by;
use crate::curve::Curve;

const FADED: f32 = 0.5;
// A scroll begins with a press too, and is over before this shows.
const LATE: (f32, Curve) = (0.12, Curve::EASE_IN);
const BACK_SECONDS: f32 = 0.25;

impl Element {
    /// Fades the element while a finger is on it, as what can be tapped does. The buttons and rows of
    /// `components` show it by themselves.
    pub fn fade_on_press(mut self) -> Self {
        let shown = signal(1.0);
        let press_look = move |is_down| {
            if is_down {
                animate_by(shown, FADED, LATE);
            } else {
                animate(shown, 1.0, BACK_SECONDS);
            }
        };
        self.handlers.get_or_insert_default().press_look = Some(Box::new(press_look));
        let shown = Prop::Reactive(Box::new(move || shown.get()));
        self.motion.get_or_insert_default().fade_by(shown);
        self
    }
}

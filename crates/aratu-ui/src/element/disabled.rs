//! What is off for a while, as a form that is being sent.

use std::cell::Cell;
use std::rc::Rc;

use aratu_reactive::{effect, signal, untrack};

use super::Element;
use super::access::AccessSpec;
use super::props::{IntoProp, Prop};
use crate::animate;
use crate::host::access::disabled_changed;

const FADED: f32 = 0.45;
const FADE_SECONDS: f32 = 0.2;

fn opacity(is_disabled: bool) -> f32 {
    if is_disabled { FADED } else { 1.0 }
}

impl Element {
    /// Turns the element and all that is in it off while `disabled` is true: it takes no taps, drags
    /// nor text, a screen reader says so, and it is faded. What scrolls still does.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        let (is_disabled, shown): (Rc<dyn Fn() -> bool>, _) = match disabled.into_prop().0 {
            Prop::Fixed(disabled) => (Rc::new(move || disabled), Prop::Fixed(opacity(disabled))),
            Prop::Reactive(read) => {
                let read: Rc<dyn Fn() -> bool> = read.into();
                let shown = fading(Rc::clone(&read));
                (read, Prop::Reactive(shown))
            }
        };
        let access = self.access.get_or_insert_default();
        access.disable_while(move || is_disabled());
        access.takes_no_fingers = true;
        self.motion.get_or_insert_default().fade_by(shown);
        self
    }
}

fn fading(is_disabled: Rc<dyn Fn() -> bool>) -> Box<dyn Fn() -> f32> {
    let was_disabled = Cell::new(untrack(&*is_disabled));
    let shown = signal(opacity(was_disabled.get()));
    effect(move || {
        let is_disabled = is_disabled();
        if was_disabled.replace(is_disabled) != is_disabled {
            animate(shown, opacity(is_disabled), FADE_SECONDS);
            disabled_changed();
        }
    });
    Box::new(move || shown.get())
}

impl AccessSpec {
    pub(super) fn disable_while(&mut self, is_disabled: impl Fn() -> bool + 'static) {
        self.disabled = Some(match self.disabled.take() {
            Some(before) => Box::new(move || before() || is_disabled()),
            None => Box::new(is_disabled),
        });
    }
}

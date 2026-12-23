//! A switch.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{
    Element, Haptic, Pan, PanAxis, PanPhase, Rgba, Shadow, Signal, Spring, effect, haptic, row,
    signal, spring, untrack,
};

use crate::theme;

const WIDTH: f32 = 52.0;
const HEIGHT: f32 = 32.0;
const KNOB_INSET: f32 = 3.0;
const KNOB_SIZE: f32 = HEIGHT - 2.0 * KNOB_INSET;
const TRAVEL: f32 = WIDTH - HEIGHT;
const MOTION: Spring = Spring::new(5.0, 1.0);

/// A switch that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Switch {
    is_on: Signal<bool>,
    label: Option<String>,
    on_change: Option<Box<dyn FnMut(bool)>>,
}

/// A switch for a setting that changes at once.
pub fn switch(is_on: Signal<bool>) -> Switch {
    Switch {
        is_on,
        label: None,
        on_change: None,
    }
}

impl Switch {
    /// Names the setting for assistive technologies.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Called after the user changes the switch.
    pub fn on_change(mut self, handler: impl FnMut(bool) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl From<Switch> for Element {
    #[track_caller]
    fn from(switch: Switch) -> Self {
        let is_on = switch.is_on;
        let position = signal(place_of(is_on.get_untracked()));
        effect(move || {
            let target = place_of(is_on.get());
            if untrack(|| position.get()) != target {
                spring(position, target, MOTION);
            }
        });
        let mut on_change = switch.on_change;
        let set = Rc::new(RefCell::new(move |now: bool| {
            if is_on.get_untracked() == now {
                return spring(position, place_of(now), MOTION);
            }
            haptic(Haptic::Light);
            is_on.set(now);
            if let Some(on_change) = &mut on_change {
                on_change(now);
            }
        }));
        let set_by_pan = Rc::clone(&set);
        let mut start = None;
        let drag = move |pan: Pan| {
            let from = *start.get_or_insert_with(|| position.get_untracked());
            let moved = (from + pan.by[0] / TRAVEL).clamp(0.0, 1.0);
            if pan.phase != PanPhase::Moved {
                start = None;
            }
            match pan.phase {
                PanPhase::Moved => position.set(moved),
                PanPhase::Released => set_by_pan.borrow_mut()(moved > 0.5),
                PanPhase::Cancelled => set_by_pan.borrow_mut()(is_on.get_untracked()),
            }
        };

        let knob = row()
            .absolute()
            .left(KNOB_INSET)
            .top(KNOB_INSET)
            .size(KNOB_SIZE, KNOB_SIZE)
            .radius(KNOB_SIZE / 2.0)
            .background(Rgba::WHITE)
            .shadow(Shadow {
                color: Rgba::new(0, 0, 0, 60),
                blur: 4.0,
                offset: [0.0, 1.0],
                spread: 0.0,
            })
            .offset(move || [position.get() * TRAVEL, 0.0]);
        row()
            .size(WIDTH, HEIGHT)
            .shrink(0.0)
            .radius(HEIGHT / 2.0)
            .background(move || {
                let colors = theme::colors();
                let off = colors.field.mix(colors.muted_text, 0.35);
                off.mix(colors.accent, position.get())
            })
            .on_tap(move || set.borrow_mut()(!is_on.get_untracked()))
            .on_pan(PanAxis::Horizontal, drag)
            .accessibility_checked(move || is_on.get())
            .accessibility_label(switch.label.unwrap_or_else(|| "Switch".into()))
            .child(knob)
    }
}

fn place_of(is_on: bool) -> f32 {
    if is_on { 1.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column};

    use super::*;

    fn app(is_on: Signal<bool>, changes: Signal<Vec<bool>>) -> Headless {
        Headless::new(400.0, 800.0, 1.0, move || {
            let wifi = switch(is_on).label("Wi-Fi");
            let wifi = wifi.on_change(move |now| changes.update(|changes| changes.push(now)));
            column().fill().child(row().child(wifi))
        })
    }

    #[test]
    fn a_tap_and_a_drag_change_the_switch() {
        let (is_on, changes) = (signal(false), signal(Vec::new()));
        let mut app = app(is_on, changes);
        app.tap("Wi-Fi");
        app.settle();
        assert!(is_on.get());

        app.drag([40.0, 16.0], [5.0, 16.0], 0.2);
        app.settle();
        assert!(!is_on.get());

        app.drag([10.0, 16.0], [34.0, 16.0], 0.2);
        app.settle();
        assert!(is_on.get(), "more than half of the way");
        assert_eq!(changes.get(), [true, false, true]);
    }

    #[test]
    fn a_change_from_the_app_moves_it_and_is_not_reported() {
        let (is_on, changes) = (signal(false), signal(Vec::new()));
        let mut app = app(is_on, changes);
        is_on.set(true);
        app.settle();
        let found = app.find("Wi-Fi").expect("a switch");
        assert_eq!(found.state.checked, Some(true));
        assert!(changes.get().is_empty());
    }
}

//! A slider.

use std::cell::RefCell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use aratu_ui::{
    Element, Haptic, Ignorable, IntoProp, Pan, PanAxis, PanPhase, Phrase, Rgba, Shadow, Signal,
    TapPosition, haptic, row, signal,
};

use crate::disabled::{Condition, Disabled};
use crate::name::name;
use crate::theme;

const HEIGHT: f32 = 44.0;
const TRACK_HEIGHT: f32 = 4.0;
const KNOB_SIZE: f32 = 26.0;
const ACCESSIBILITY_STEPS: f32 = 10.0;

/// A slider that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Slider {
    value: Signal<f32>,
    range: RangeInclusive<f32>,
    step: Option<f32>,
    label: Option<String>,
    disabled: Option<Condition>,
    on_release: Option<Box<dyn FnMut(f32)>>,
}

/// A slider for a value from 0 to 1, or in another `range`.
pub fn slider(value: Signal<f32>) -> Slider {
    Slider {
        value,
        range: 0.0..=1.0,
        step: None,
        label: None,
        disabled: None,
        on_release: None,
    }
}

impl Slider {
    pub fn range(mut self, range: RangeInclusive<f32>) -> Self {
        self.range = range;
        self
    }

    /// Rounds the value to multiples of `step` from the start of the range.
    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    /// Names the value for assistive technologies.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Stays where it is while `disabled` is true.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.disabled = Some(disabled.into_reader());
        self
    }

    /// Called with the value when the user lets it go.
    pub fn on_release<R: Ignorable>(mut self, mut handler: impl FnMut(f32) -> R + 'static) -> Self {
        self.on_release = Some(Box::new(move |value| {
            handler(value);
        }));
        self
    }
}

#[derive(Clone, Copy)]
struct Scale {
    start: f32,
    end: f32,
    step: Option<f32>,
}

impl Scale {
    fn value_at(self, fraction: f32) -> f32 {
        let length = self.end - self.start;
        let distance = fraction.clamp(0.0, 1.0) * length;
        let distance = match self.step {
            Some(step) if step > 0.0 => ((distance / step).round() * step).min(length),
            _ => distance,
        };
        self.start + distance
    }

    fn fraction_of(self, value: f32) -> f32 {
        let length = self.end - self.start;
        if length > 0.0 {
            ((value - self.start) / length).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

impl From<Slider> for Element {
    #[track_caller]
    fn from(slider: Slider) -> Self {
        let value = slider.value;
        let scale = Scale {
            start: *slider.range.start(),
            end: *slider.range.end(),
            step: slider.step,
        };
        let fraction = move || scale.fraction_of(value.get());
        let disabled = Disabled::when(slider.disabled);
        let on_release = Rc::new(RefCell::new(slider.on_release));
        let release = move || {
            if let Some(on_release) = &mut *on_release.borrow_mut() {
                on_release(value.get_untracked());
            }
        };
        let (release_step, release_tap) = (release.clone(), release.clone());

        let stays = disabled.clone();
        let mut start = None;
        let drag = move |pan: Pan| {
            if stays.is_now() {
                start = None;
                return;
            }
            let from = *start.get_or_insert_with(|| scale.fraction_of(value.get_untracked()));
            let length = (pan.size[0] - KNOB_SIZE).max(1.0);
            let before = value.get_untracked();
            let now = scale.value_at(from + pan.by[0] / length);
            value.set(now);
            if now != before && scale.step.is_some() {
                haptic(Haptic::Selection);
            }
            if pan.phase != PanPhase::Moved {
                start = None;
                release();
            }
        };
        let jump = move |TapPosition { about, size }: TapPosition| {
            let length = (size[0] - KNOB_SIZE).max(1.0);
            value.set(scale.value_at(about[0] / length + 0.5));
            release_tap();
        };
        let step = move |is_up: bool| {
            let by = scale
                .step
                .unwrap_or((scale.end - scale.start) / ACCESSIBILITY_STEPS);
            let by = scale.fraction_of(scale.start + by);
            let from = scale.fraction_of(value.get_untracked());
            value.set(scale.value_at(if is_up { from + by } else { from - by }));
            release_step();
        };

        let track = |color: fn() -> Rgba| {
            let track = row()
                .absolute()
                .top((HEIGHT - TRACK_HEIGHT) / 2.0)
                .left(0.0)
                .height(TRACK_HEIGHT)
                .radius(TRACK_HEIGHT / 2.0)
                .background(color);
            disabled.fade(track)
        };
        let press = signal(false);
        let knob = row()
            .relative()
            .size(KNOB_SIZE, KNOB_SIZE)
            .radius(KNOB_SIZE / 2.0)
            .border(0.5, theme::border)
            .shadow(move || Shadow {
                color: Rgba::new(0, 0, 0, 70),
                blur: if press.get() { 10.0 } else { 5.0 },
                offset: [0.0, 1.0],
                spread: 0.0,
            });
        let whole = row()
            .height(HEIGHT)
            .shrink(0.0)
            .center()
            .on_pan(PanAxis::Horizontal, drag)
            .on_tap_at(disabled.guard(jump))
            .on_press(move |is_down| press.set(is_down))
            .on_accessibility_step(step)
            .accessibility_value(move || format!("{:.0}%", fraction() * 100.0))
            .child(track(theme::field).right(0.0))
            .child(track(theme::accent).width_fraction(fraction))
            .child(row().flex(move || fraction().max(0.0001)))
            .child(disabled.knob(knob))
            .child(row().flex(move || (1.0 - fraction()).max(0.0001)));
        disabled.tell(name(whole, slider.label, Phrase::Slider))
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column};

    use super::*;

    #[test]
    fn a_drag_moves_the_value_along_the_range() {
        let (volume, released) = (signal(20.0), signal(Vec::new()));
        let mut app = Headless::new(226.0, 800.0, 1.0, move || {
            let slider = slider(volume)
                .range(0.0..=100.0)
                .step(5.0)
                .label("Volume")
                .on_release(move |value| released.update(|released| released.push(value)));
            column().fill().child(slider)
        });
        app.drag([50.0, 22.0], [121.0, 22.0], 0.2);
        assert_eq!(volume.get(), 50.0, "to the nearest step");
        app.drag([110.0, 22.0], [900.0, 22.0], 0.2);
        assert_eq!(volume.get(), 100.0);
        assert_eq!(released.get(), [50.0, 100.0]);
        let found = app.find("Volume").expect("a slider");
        assert_eq!(found.value, "100%");
        assert!(found.state.adjustable);
    }

    #[test]
    fn a_step_never_leaves_the_range() {
        let scale = Scale {
            start: 1.0,
            end: 10.0,
            step: Some(4.0),
        };
        assert_eq!(scale.value_at(0.5), 5.0);
        assert_eq!(scale.value_at(1.0), 9.0);
        assert_eq!(scale.value_at(-3.0), 1.0);
    }
}

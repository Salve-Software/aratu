//! A number with a button at each side.

pub(crate) mod number;

use std::cell::RefCell;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::time::Duration;

use aratu_ui::{
    Element, Haptic, Ignorable, IntoProp, Pan, PanPhase, Phrase, Rgba, Signal, Weight, after,
    column, effect, haptic, icon, row, signal, text, untrack,
};

use crate::button::{MOST_GROWTH_IN_A_CIRCLE, show_press};
use crate::disabled::{Condition, Disabled};
use crate::icons;
use crate::theme;
use number::Number;

const HEIGHT: f32 = 44.0;
const LEAST_NUMBER: f32 = 36.0;
const PRESSED_OPACITY: f32 = 0.1;
const FADED: f32 = 0.3;
const BETWEEN_STEPS: Duration = Duration::from_millis(100);

type TextOf<T> = Rc<dyn Fn(T) -> String>;
type OnChange<T> = Box<dyn FnMut(T)>;

/// A stepper that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Stepper<T> {
    value: Signal<T>,
    range: Option<RangeInclusive<T>>,
    step: T,
    text_of: Option<TextOf<T>>,
    label: Option<String>,
    disabled: Option<Condition>,
    on_change: Option<OnChange<T>>,
}

/// A number between two buttons, which take one from it and add one. It goes from 0 up, or in another
/// `range`. A button that is held goes on.
pub fn stepper<T: Number>(value: Signal<T>) -> Stepper<T> {
    Stepper {
        value,
        range: None,
        step: T::ONE,
        text_of: None,
        label: None,
        disabled: None,
        on_change: None,
    }
}

impl<T: Number> Stepper<T> {
    pub fn range(mut self, range: RangeInclusive<T>) -> Self {
        self.range = Some(range);
        self
    }

    /// Sets how much a tap adds or takes.
    pub fn step(mut self, step: T) -> Self {
        self.step = step;
        self
    }

    /// Shows the number in other words, as in `|weight| format!("{weight} kg")`.
    pub fn text(mut self, text_of: impl Fn(T) -> String + 'static) -> Self {
        self.text_of = Some(Rc::new(text_of));
        self
    }

    /// Names the number for assistive technologies.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Keeps the number as it is while `disabled` is true.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.disabled = Some(disabled.into_reader());
        self
    }

    /// Called after the user changes the number.
    pub fn on_change<R: Ignorable>(mut self, mut handler: impl FnMut(T) -> R + 'static) -> Self {
        self.on_change = Some(Box::new(move |value| {
            handler(value);
        }));
        self
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Down,
    Up,
}

struct Count<T> {
    value: Signal<T>,
    range: RangeInclusive<T>,
    step: T,
    disabled: Disabled,
    on_change: RefCell<Option<OnChange<T>>>,
}

impl<T: Number> Count<T> {
    fn next(&self, way: Way) -> T {
        let now = self.value.get();
        let next = match way {
            Way::Down => now.less(self.step),
            Way::Up => now.more(self.step),
        };
        let (start, end) = (*self.range.start(), *self.range.end());
        if next > end {
            end
        } else if next < start {
            start
        } else {
            next
        }
    }

    fn can_go(&self, way: Way) -> bool {
        !self.disabled.holds() && self.next(way) != self.value.get()
    }

    fn opacity_of(&self, way: Way) -> f32 {
        if self.can_go(way) {
            1.0
        } else {
            theme::shown().seen_though_pale(FADED)
        }
    }

    fn go(&self, way: Way) {
        if !untrack(|| self.can_go(way)) {
            return;
        }
        let next = untrack(|| self.next(way));
        haptic(Haptic::Selection);
        self.value.set(next);
        if let Some(on_change) = &mut *self.on_change.borrow_mut() {
            on_change(next);
        }
    }
}

impl<T: Number> From<Stepper<T>> for Element {
    #[track_caller]
    fn from(stepper: Stepper<T>) -> Self {
        let step = stepper.step;
        let written: TextOf<T> = Rc::new(move |value| value.written(step));
        let text_of = stepper.text_of.unwrap_or(written);
        let ends = stepper.range.as_ref();
        let ends = ends.map(|range| [*range.start(), *range.end()].map(|end| text_of(end)));
        let count = Rc::new(Count {
            value: stepper.value,
            range: stepper.range.unwrap_or(T::ZERO..=T::MOST),
            step,
            disabled: Disabled::when(stepper.disabled),
            on_change: RefCell::new(stepper.on_change),
        });
        let label = stepper.label;
        let ground = row().radius(theme::radius()).background(theme::field);
        theme::outlined_for_contrast(ground)
            .min_height(HEIGHT)
            .shrink(0.0)
            .child(side_button(&count, Way::Down, label.clone()))
            .child(number_between(&count, text_of, ends, label.clone()))
            .child(side_button(&count, Way::Up, label))
    }
}

// As wide as both ends of the range, so that no button leaves the finger as the number changes.
fn number_between<T: Number>(
    count: &Rc<Count<T>>,
    text_of: TextOf<T>,
    ends: Option<[String; 2]>,
    label: Option<String>,
) -> Element {
    let number = |content: Element| {
        let content = content.font_size(17.0).weight(Weight::SEMIBOLD);
        content.tabular_figures().max_lines(1)
    };
    let (value, read) = (count.value, Rc::clone(&text_of));
    let ends = ends.into_iter().flatten().map(|end| {
        let end = number(text(end)).color(Rgba::TRANSPARENT);
        end.height(0.0).accessibility_hidden()
    });
    let shown = number(text(move || text_of(value.get()))).color(theme::text);
    let step = Rc::clone(count);
    let element = column()
        .min_width(LEAST_NUMBER)
        .center()
        .on_accessibility_step(move |is_up| step.go(if is_up { Way::Up } else { Way::Down }))
        .children(ends)
        .child(count.disabled.mute(shown, theme::text, theme::muted_text));
    let element = count.disabled.tell(element);
    match label {
        Some(label) => {
            let element = element.accessibility_label(label);
            element.accessibility_value(move || read(value.get()))
        }
        None => element,
    }
}

fn side_button<T: Number>(count: &Rc<Count<T>>, way: Way, label: Option<String>) -> Element {
    let (image, phrase) = match way {
        Way::Down => (icons::MINUS, Phrase::Decrease),
        Way::Up => (icons::ADD, Phrase::Increase),
    };
    let name = move || match &label {
        Some(label) => format!("{}, {label}", phrase.text()),
        None => phrase.text().to_owned(),
    };
    let (press, is_held, ticks) = (signal(0.0), signal(false), signal(0_u32));
    let [tapped, held, repeated, pressed, shown, told] = [(); 6].map(|()| Rc::clone(count));
    effect(move || {
        ticks.get();
        if is_held.get() {
            let repeated = Rc::clone(&repeated);
            after(BETWEEN_STEPS, move || {
                repeated.go(way);
                ticks.update(|ticks| *ticks = ticks.wrapping_add(1));
            });
        }
    });
    let hold = move |pan: Pan| {
        let goes_on = pan.phase == PanPhase::Moved;
        if goes_on != is_held.get_untracked() {
            if goes_on {
                held.go(way);
            }
            show_press(press, goes_on);
            is_held.set(goes_on);
        }
    };
    let image = icon(image).font_size(18.0).color(theme::text);
    let image = image.max_text_scale(MOST_GROWTH_IN_A_CIRCLE);
    row()
        .width(HEIGHT)
        .center()
        .radius(theme::radius())
        .background(move || theme::text().with_opacity(press.get() * PRESSED_OPACITY))
        .on_press(move |is_down| show_press(press, is_down && untrack(|| pressed.can_go(way))))
        .on_tap(move || tapped.go(way))
        .on_held_pan(hold)
        .accessibility_label(name)
        .accessibility_disabled(move || !told.can_go(way))
        .child(image.opacity(move || shown.opacity_of(way)))
}

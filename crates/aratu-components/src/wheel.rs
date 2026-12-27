//! A wheel of values that a finger turns.

use std::rc::Rc;

use aratu_ui::{
    Element, Haptic, Justify, Pan, PanAxis, PanPhase, Phrase, Signal, Spring, column, effect,
    haptic, memo, prefers_more_contrast, row, signal, spring, spring_from, text, untrack,
};

use crate::grab::grab;
use crate::name::name;
use crate::theme;

const ITEM_HEIGHT: f32 = 38.0;
const VISIBLE_ITEMS: f32 = 5.0;
const FADE_PER_ITEM: f32 = 0.3;
const SHRINK_PER_ITEM: f32 = 0.06;
const EDGE_RESISTANCE: f32 = 0.35;
const COAST_SECONDS: f32 = 0.25;
const MOTION: Spring = Spring::new(2.6, 1.0);

/// A wheel that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Wheel {
    selected: Signal<usize>,
    count: usize,
    text_of: Rc<dyn Fn(usize) -> String>,
    label: Option<String>,
}

/// One value among `count`, in a wheel that turns with the finger. `selected` is its index.
pub fn wheel(
    selected: Signal<usize>,
    count: usize,
    text_of: impl Fn(usize) -> String + 'static,
) -> Wheel {
    Wheel {
        selected,
        count,
        text_of: Rc::new(text_of),
        label: None,
    }
}

impl Wheel {
    /// Names the value for assistive technologies.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

#[derive(Clone, Copy)]
struct Turning {
    position: Signal<f32>,
    selected: Signal<usize>,
    last: f32,
}

impl Turning {
    fn follow_selection(self) {
        let Self {
            position, selected, ..
        } = self;
        effect(move || {
            let target = (selected.get() as f32).min(self.last);
            if untrack(|| position.get()).round() != target {
                spring(position, target, MOTION);
            }
        });
    }

    fn turn_to(self, position: f32) {
        let inside = position.clamp(0.0, self.last);
        let next = inside + (position - inside) * EDGE_RESISTANCE;
        if next.round() != self.position.get_untracked().round() {
            haptic(Haptic::Selection);
        }
        self.position.set(next);
    }

    fn let_go(self, speed: f32) {
        let now = self.position.get_untracked();
        let target = (now + speed * COAST_SECONDS).round().clamp(0.0, self.last);
        spring_from(self.position, target, speed, MOTION);
        self.selected.set(target as usize);
    }

    fn drag(self) -> impl FnMut(Pan) {
        let mut start = None;
        move |pan| {
            let from = grab(&mut start, self.position);
            self.turn_to(from - pan.by[1] / ITEM_HEIGHT);
            if pan.phase != PanPhase::Moved {
                start = None;
                self.let_go(-pan.speed[1] / ITEM_HEIGHT);
            }
        }
    }
}

impl From<Wheel> for Element {
    #[track_caller]
    fn from(wheel: Wheel) -> Self {
        let selected = wheel.selected;
        let last = wheel.count.saturating_sub(1) as f32;
        let turning = Turning {
            position: signal((selected.get_untracked() as f32).min(last)),
            selected,
            last,
        };
        turning.follow_selection();
        let position = turning.position;
        let count = wheel.count;
        let reach = (VISIBLE_ITEMS / 2.0).ceil();
        let shown = memo(move || {
            let middle = position.get();
            let first = (middle - reach).floor().max(0.0) as usize;
            let end = ((middle + reach).ceil() + 1.0).max(0.0) as usize;
            (first, end.min(count))
        });

        let top = ITEM_HEIGHT * (VISIBLE_ITEMS - 1.0) / 2.0;
        let text_of = Rc::clone(&wheel.text_of);
        let fade = if untrack(prefers_more_contrast) {
            0.0
        } else {
            FADE_PER_ITEM
        };
        let item = move |index: usize| {
            let distance = move || (index as f32 - position.get()).abs();
            let name = text(text_of(index))
                .font_size(20.0)
                .color(theme::text)
                .max_lines(1);
            row()
                .absolute()
                .top(top)
                .left(0.0)
                .right(0.0)
                .height(ITEM_HEIGHT)
                .center()
                .justify(Justify::Center)
                .slide(move || [0.0, index as f32 - position.get()])
                .opacity(move || (1.0 - fade * distance()).clamp(0.0, 1.0))
                .scale(move || (1.0 - SHRINK_PER_ITEM * distance()).max(0.5))
                .on_tap(move || selected.set(index))
                .child(name)
        };
        let middle = row()
            .absolute()
            .top(top)
            .left(0.0)
            .right(0.0)
            .height(ITEM_HEIGHT)
            .radius(theme::radius() - 2.0)
            .background(theme::field);
        let middle = theme::outlined_for_contrast(middle);
        let items = column().clip().absolute().inset(0.0).each_value(
            move || {
                let (first, end) = shown.get();
                (first..end).collect()
            },
            item,
        );
        let step = move |is_up: bool| {
            let now = selected.get_untracked();
            let next = if is_up {
                now + 1
            } else {
                now.saturating_sub(1)
            };
            selected.set(next.min(last as usize));
        };
        let text_of = wheel.text_of;
        let turned = column()
            .height(ITEM_HEIGHT * VISIBLE_ITEMS)
            .shrink(0.0)
            .on_pan(PanAxis::Vertical, turning.drag())
            .on_accessibility_step(step)
            .accessibility_value(move || {
                if count == 0 {
                    return String::new();
                }
                text_of(selected.get().min(count - 1))
            })
            .child(middle)
            .child(items);
        name(turned, wheel.label, Phrase::Wheel)
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::Headless;

    use super::*;

    fn hours(selected: Signal<usize>) -> Headless {
        Headless::new(100.0, 190.0, 1.0, move || {
            let hours = wheel(selected, 24, |hour| format!("{hour:02}"));
            column().fill().child(hours.label("Hour"))
        })
    }

    #[test]
    fn a_slow_drag_stops_at_the_nearest_value() {
        let hour = signal(8);
        let mut app = hours(hour);
        app.drag([50.0, 100.0], [50.0, 100.0 - 2.2 * ITEM_HEIGHT], 2.0);
        app.settle();
        assert_eq!(hour.get(), 10);
        let found = app.find("Hour").expect("the wheel");
        assert_eq!((&*found.value, found.state.adjustable), ("10", true));
    }

    #[test]
    fn a_throw_goes_further_and_never_past_the_ends() {
        let hour = signal(8);
        let mut app = hours(hour);
        app.drag([50.0, 160.0], [50.0, 60.0], 0.05);
        app.settle();
        assert!(hour.get() > 12, "{}", hour.get());

        for _ in 0..4 {
            app.drag([50.0, 160.0], [50.0, 10.0], 0.05);
        }
        app.settle();
        assert_eq!(hour.get(), 23);
    }

    #[test]
    fn a_value_set_from_outside_turns_the_wheel() {
        let hour = signal(3);
        let mut app = hours(hour);
        hour.set(20);
        app.settle();
        app.drag([50.0, 100.0], [50.0, 100.0 + ITEM_HEIGHT], 2.0);
        app.settle();
        assert_eq!(hour.get(), 19, "it turned from the new value");
    }
}

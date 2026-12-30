//! Buttons.

use std::rc::Rc;

use aratu_ui::{
    Element, Icon, Ignorable, Insets, IntoProp, IntoText, Mistake, Rgba, Signal, TextAlign, Weight,
    animate, icon, row, show, signal, text, untrack,
};

use crate::progress::spinner;
use crate::theme;

pub(crate) const PRESSED_SHADE: f32 = 0.16;
const RELEASE_SECONDS: f32 = 0.25;
const PADDING_ABOVE: f32 = 8.0;
pub(crate) const MOST_GROWTH_IN_A_CIRCLE: f32 = 1.4;

/// What a button is for, which gives it its colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    #[default]
    Primary,
    Secondary,
    Plain,
    Danger,
    /// Only words, in the color for what deletes.
    PlainDanger,
}

impl ButtonKind {
    pub(crate) fn colors(self) -> [Rgba; 2] {
        let colors = theme::colors();
        match self {
            Self::Primary => [colors.accent, colors.on_accent],
            Self::Secondary => [colors.field, colors.text],
            Self::Plain => [colors.accent.with_opacity(0.0), colors.accent],
            Self::Danger => [colors.danger, colors.on_accent],
            Self::PlainDanger => [colors.danger.with_opacity(0.0), colors.danger],
        }
    }
}

type Condition = Box<dyn Fn() -> bool>;

/// A button that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Button {
    element: Element,
    label: Option<Element>,
    icon: Option<Icon>,
    is_small: bool,
    state: ButtonState,
    on_tap: Option<Box<dyn FnMut()>>,
}

struct ButtonState {
    kind: ButtonKind,
    press: Signal<f32>,
    disabled: Option<Condition>,
    busy: Option<Condition>,
}

impl ButtonState {
    fn is_disabled(&self) -> bool {
        self.disabled.as_ref().is_some_and(|disabled| disabled())
    }

    fn is_busy(&self) -> bool {
        self.busy.as_ref().is_some_and(|busy| busy())
    }

    fn is_off(&self) -> bool {
        self.is_disabled() || self.is_busy()
    }

    fn fill(&self) -> Rgba {
        let [fill, ink] = self.kind.colors();
        match (self.is_disabled(), self.kind) {
            (true, ButtonKind::Plain | ButtonKind::PlainDanger) => fill,
            (true, _) => theme::field(),
            (false, _) => fill.mix(ink, self.press.get() * PRESSED_SHADE),
        }
    }

    fn ink(&self) -> Rgba {
        let [_, ink] = self.kind.colors();
        match (self.is_busy(), self.is_disabled()) {
            (true, _) => ink.with_opacity(0.0),
            (false, true) => theme::muted_text(),
            (false, false) => ink,
        }
    }
}

#[track_caller]
pub fn button<Kind>(label: impl IntoText<Kind>) -> Button {
    Button {
        label: Some(text(label)),
        ..Button::around(row())
    }
}

/// A button with an icon in a circle in place of words, over the end of a list to add to it or beside
/// a field to send that. The label is for screen readers. An `icon_button` has no color behind it.
#[track_caller]
pub fn round_button<Kind>(image: Icon, label: impl IntoText<Kind>) -> Button {
    Button {
        icon: Some(image),
        ..Button::around(row().accessibility_label(label))
    }
}

impl Button {
    fn around(element: Element) -> Self {
        Self {
            element,
            label: None,
            icon: None,
            is_small: false,
            state: ButtonState {
                kind: ButtonKind::default(),
                press: signal(0.0),
                disabled: None,
                busy: None,
            },
            on_tap: None,
        }
    }

    pub fn on_tap<R: Ignorable>(mut self, mut handler: impl FnMut() -> R + 'static) -> Self {
        self.on_tap = Some(Box::new(move || {
            handler();
        }));
        self
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.state.kind = kind;
        self
    }

    pub fn small(mut self) -> Self {
        self.is_small = true;
        self
    }

    /// Shows an icon before the label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Ignores taps while `disabled` is true.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.state.disabled = Some(disabled.into_reader());
        self
    }

    /// Shows a spinner instead of the label while `busy` is true, and ignores taps.
    pub fn busy<Kind>(mut self, busy: impl IntoProp<bool, Kind>) -> Self {
        self.state.busy = Some(busy.into_reader());
        self
    }
}

impl From<Button> for Element {
    #[track_caller]
    fn from(button: Button) -> Self {
        let (kind, press) = (button.state.kind, button.state.press);
        let can_be_busy = button.state.busy.is_some();
        let state = Rc::new(button.state);
        let color = |read: fn(&ButtonState) -> Rgba| {
            let state = Rc::clone(&state);
            move || read(&state)
        };
        let condition = |read: fn(&ButtonState) -> bool| {
            let state = Rc::clone(&state);
            move || read(&state)
        };
        let height = height(button.is_small);
        let (side, size) = if button.is_small {
            (14.0, 15.0)
        } else {
            (20.0, 16.0)
        };

        let element = if button.label.is_some() {
            let padding = Insets::horizontal(side) + Insets::vertical(PADDING_ABOVE);
            let element = button.element.min_height(height).gap(8.0);
            element.padding_edges(padding).radius(theme::radius())
        } else {
            button.element.size(height, height).radius(height / 2.0)
        };
        let mut element = element
            .shrink(0.0)
            .center()
            .background(color(ButtonState::fill))
            .on_press(move |is_down| show_press(press, is_down))
            .accessibility_disabled(condition(ButtonState::is_off));
        if kind == ButtonKind::Secondary {
            element = theme::outlined_for_contrast(element);
        }
        if let Some(mut on_tap) = button.on_tap {
            let is_off = condition(ButtonState::is_off);
            element = element.on_tap(move || {
                if !is_off() {
                    on_tap();
                }
            });
        } else if cfg!(debug_assertions) && !untrack(|| state.is_off()) {
            element.tell(Mistake::DeadButton);
        }
        if let Some(image) = button.icon {
            let image = icon(image).font_size(size + 4.0);
            let image = if button.label.is_some() {
                image
            } else {
                image.max_text_scale(MOST_GROWTH_IN_A_CIRCLE)
            };
            element = element.child(image.color(color(ButtonState::ink)));
        }
        if let Some(label) = button.label {
            let label = label.font_size(size).weight(Weight::SEMIBOLD);
            let label = label.text_align(TextAlign::Center);
            element = element.child(label.color(color(ButtonState::ink)));
        }
        if can_be_busy {
            let arc = move || spinner().color(move || kind.colors()[1]);
            let arc = show(condition(ButtonState::is_busy), arc);
            element = element.child(arc.absolute().inset(0.0).center());
        }
        element
    }
}

pub(crate) fn height(is_small: bool) -> f32 {
    if is_small { 36.0 } else { 48.0 }
}

pub(crate) fn show_press(press: Signal<f32>, is_down: bool) {
    if is_down {
        press.set(1.0);
    } else {
        animate(press, 0.0, RELEASE_SECONDS);
    }
}

/// An icon to tap. The label is for assistive technologies. Both can follow a signal, as in a button
/// that plays and pauses.
#[track_caller]
pub fn icon_button<IconKind, LabelKind, R: Ignorable>(
    image: impl IntoProp<Icon, IconKind>,
    label: impl IntoText<LabelKind>,
    on_tap: impl FnMut() -> R + 'static,
) -> Element {
    let press = signal(0.0);
    let image = icon(image)
        .font_size(24.0)
        .max_text_scale(MOST_GROWTH_IN_A_CIRCLE)
        .color(theme::text);
    row()
        .size(44.0, 44.0)
        .shrink(0.0)
        .center()
        .radius(22.0)
        .background(move || theme::text().with_opacity(press.get() * 0.1))
        .on_press(move |is_down| show_press(press, is_down))
        .on_tap(on_tap)
        .accessibility_label(label)
        .child(image)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column, take_warnings};

    use super::*;

    #[test]
    fn a_round_button_has_its_name() {
        let taps = signal(0);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let send = round_button(Icon::new(""), "Send");
            let send = send.on_tap(move || taps.update(|taps| *taps += 1));
            column().fill().align(aratu_ui::Align::Start).child(send)
        });
        let [_, _, width, height] = app.find("Send").expect("the button").frame;
        assert_eq!([width, height], [48.0, 48.0]);
        app.tap("Send");
        assert_eq!(taps.get(), 1);
    }

    #[test]
    fn a_button_that_is_off_ignores_taps() {
        let (taps, is_disabled, is_busy) = (signal(0), signal(true), signal(false));
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let save = button("Save")
                .on_tap(move || taps.update(|taps| *taps += 1))
                .disabled(is_disabled)
                .busy(is_busy);
            column().fill().child(save)
        });
        app.tap("Save");
        assert!(app.find("Save").is_some_and(|save| save.state.disabled));
        is_disabled.set(false);
        app.tap("Save");
        is_busy.set(true);
        app.tap("Save");
        assert_eq!(taps.get(), 1);
    }

    fn told_of(make: fn() -> Button) -> Vec<Mistake> {
        take_warnings();
        Headless::new(400.0, 800.0, 1.0, move || column().child(make()));
        let told = take_warnings().into_iter();
        told.map(|warning| warning.mistake).collect()
    }

    #[test]
    fn a_button_that_does_nothing_is_told_in_development() {
        assert_eq!(told_of(|| button("Save")), [Mistake::DeadButton]);
        let send = || round_button(Icon::new(""), "Send");
        assert_eq!(told_of(send), [Mistake::DeadButton]);
        assert!(told_of(|| button("Save").on_tap(|| {})).is_empty());
        assert!(told_of(|| button("Save").disabled(true)).is_empty());
        assert!(told_of(|| button("Save").busy(|| true)).is_empty());
    }

    #[test]
    fn a_button_is_large_enough_for_a_finger() {
        let app = Headless::new(400.0, 800.0, 1.0, || {
            column()
                .fill()
                .child(button("Ok").on_tap(|| {}))
                .child(icon_button(Icon::new(""), "Close", || {}))
        });
        for label in ["Ok", "Close"] {
            let [_, _, width, height] = app.find(label).expect("a button").frame;
            assert!(
                width >= 44.0 && height >= 44.0,
                "{label}: {width} by {height}"
            );
        }
    }
}

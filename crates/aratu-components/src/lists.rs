//! Cards, separators and the rows of a list.

use std::rc::Rc;

use aratu_ui::{
    Align, Curve, Element, Haptic, Icon, Ignorable, Insets, IntoProp, IntoText, Rgba, Signal,
    animate, column, haptic, icon, row, signal,
};

use crate::badge::{Badge, MOTION, badge};
use crate::beside::Beside;
use crate::button::show_press;
use crate::disabled::{Condition, Disabled};
use crate::icons;
use crate::stepper::{Stepper, number::Number};
use crate::switch::switch;
use crate::text::{body, caption};
use crate::theme;

const PRESS_SECONDS: f32 = 0.12;
const GAP: f32 = 14.0;
const ICON: f32 = 24.0;
const SPACE_BELOW: f32 = 6.0;

/// A box for things that belong together. Rows go to its edges, with a line between them that begins at their
/// words, and what else is in it has its padding.
#[track_caller]
pub fn card() -> Element {
    column()
        .dividing_rows()
        .padding(16.0)
        .gap(12.0)
        .radius(card_radius())
        .background(theme::surface)
        .border(1.0, theme::border)
}

// A row that is pressed is as round, for it to stay inside of a card with no padding.
pub(crate) fn card_radius() -> f32 {
    theme::radius() + 4.0
}

/// A thin line between two elements.
#[track_caller]
pub fn separator() -> Element {
    let line = row().height(1.0).shrink(0.0);
    line.background(theme::border).as_line()
}

/// A row that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct ListRow {
    title: Element,
    subtitle: Option<Element>,
    below: Option<Element>,
    leading: Option<Element>,
    words_after: [f32; 2],
    value: Option<Element>,
    badge: Option<Badge>,
    trailing: Option<Element>,
    has_chevron: bool,
    is_danger: bool,
    is_on: Option<Signal<bool>>,
    stepper: Option<Element>,
    disabled: Option<Condition>,
    on_tap: Option<Box<dyn FnMut()>>,
}

/// A row with a title, for a list, a menu or a page of settings. It goes to the edges of the `card` or the page
/// around it.
#[track_caller]
pub fn list_row<Kind>(title: impl IntoText<Kind>) -> ListRow {
    ListRow {
        title: body(title),
        subtitle: None,
        below: None,
        leading: None,
        words_after: [0.0; 2],
        value: None,
        badge: None,
        trailing: None,
        has_chevron: false,
        is_danger: false,
        is_on: None,
        stepper: None,
        disabled: None,
        on_tap: None,
    }
}

impl ListRow {
    pub fn subtitle<Kind>(mut self, subtitle: impl IntoText<Kind>) -> Self {
        self.subtitle = Some(caption(subtitle));
        self
    }

    /// Puts an element under the texts, such as a `progress_bar`.
    pub fn below(mut self, element: impl Into<Element>) -> Self {
        self.below = Some(element.into());
        self
    }

    pub fn icon(mut self, image: Icon) -> Self {
        let image = icon(image).font_size(ICON).color(theme::accent);
        self = self.leading(image);
        self.words_after = [GAP, ICON];
        self
    }

    /// Puts an element before the title.
    pub fn leading(mut self, element: impl Into<Element>) -> Self {
        let element = element.into();
        let width = element.fixed_width();
        self.words_after = [width.map_or(0.0, |width| width + GAP), 0.0];
        self.leading = Some(element);
        self
    }

    /// Says a second thing at the end of the row, such as what a setting is set to.
    pub fn value<Kind>(mut self, value: impl IntoText<Kind>) -> Self {
        self.value = Some(body(value).color(theme::muted_text));
        self
    }

    /// Says how many there are of something new at the end of the row, as `badge` does.
    pub fn badge<Kind: 'static>(mut self, count: impl IntoText<Kind>) -> Self {
        self.badge = Some(badge(count));
        self
    }

    /// Puts an element at the end of the row, or under the title where a line has no room for both.
    pub fn trailing(mut self, element: impl Into<Element>) -> Self {
        self.trailing = Some(element.into());
        self
    }

    /// Ends the row with a switch, which changes with a tap anywhere on the row.
    pub fn switch(mut self, is_on: Signal<bool>) -> Self {
        self.is_on = Some(is_on);
        self.trailing = None;
        self.on_tap(move || {
            haptic(Haptic::Light);
            is_on.update(|is_on| *is_on = !*is_on);
        })
    }

    /// Puts a `stepper` at the end of the row, or under the title where a line has no room for both.
    pub fn stepper<T: Number>(mut self, stepper: Stepper<T>) -> Self {
        self.stepper = Some(stepper.into());
        self
    }

    /// Shows that a tap opens another screen.
    pub fn chevron(mut self) -> Self {
        self.has_chevron = true;
        self
    }

    /// Has the title in the color for what cannot be taken back, such as deleting an account.
    pub fn danger(mut self) -> Self {
        self.is_danger = true;
        self
    }

    /// Takes no taps while `disabled` is true, and neither does what is in the row.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.disabled = Some(disabled.into_reader());
        self
    }

    pub fn on_tap<R: Ignorable>(mut self, mut handler: impl FnMut() -> R + 'static) -> Self {
        self.on_tap = Some(Box::new(move || {
            handler();
        }));
        self
    }
}

impl From<ListRow> for Element {
    #[track_caller]
    fn from(list_row: ListRow) -> Self {
        let disabled = Disabled::when(list_row.disabled);
        let (title, ink): (_, fn() -> Rgba) = if list_row.is_danger {
            (list_row.title.color(theme::danger), theme::danger)
        } else {
            (list_row.title, theme::text)
        };
        let title = disabled.mute(title, ink, theme::muted_text);
        let is_alone = list_row.subtitle.is_none() && list_row.below.is_none();
        let texts = if is_alone {
            title
        } else {
            let below = list_row.below;
            let below = below.map(|below| column().padding_top(SPACE_BELOW).child(below));
            let texts = column().gap(2.0).child(title);
            texts.children(list_row.subtitle).children(below)
        };
        let texts = texts.grow(1.0);
        let trailing = list_row.trailing.map(|element| disabled.turn_off(element));
        let own_switch = list_row.is_on.map(|is_on| {
            let mut own = switch(is_on);
            if let Some(condition) = disabled.condition() {
                own = own.disabled(condition);
            }
            Element::from(own).accessibility_hidden()
        });
        let stepper = list_row.stepper.map(|element| disabled.turn_off(element));
        let mut value = list_row.value;
        let badge = list_row.badge.filter(|badge| !badge.is_nothing());
        let badge = badge.map(|badge| {
            if !badge.is_fixed {
                value = value.take().map(|value| value.animate_layout(MOTION));
            }
            disabled.mute_badge(badge)
        });
        let beside = [value, stepper, trailing].into_iter().flatten();
        let [points, letters] = list_row.words_after;
        let mut element = row()
            .as_row(points, letters)
            .min_height(52.0)
            .shrink(0.0)
            .align(Align::Center)
            .gap(GAP)
            .padding_edges(Insets::horizontal(16.0) + Insets::vertical(10.0))
            .children(list_row.leading.map(|element| disabled.turn_off(element)))
            .child(beside.fold(texts, with_beside))
            .children(badge)
            .children(own_switch);
        if list_row.has_chevron {
            let arrow = icon(icons::RIGHT).font_size(18.0).color(theme::muted_text);
            element = element.child(disabled.fade(arrow));
        }
        if let Some(mut on_tap) = list_row.on_tap {
            let (press, stays) = (signal(0.0), disabled.clone());
            element = element
                .radius(card_radius())
                .background(move || theme::text().with_opacity(press.get() * 0.07))
                .on_press(move |is_down| show_press_of_row(press, is_down && !stays.is_now()))
                .on_tap_at(disabled.guard(move |_| on_tap()));
        }
        if let Some(is_on) = list_row.is_on {
            element = element.accessibility_checked(is_on);
        }
        disabled.tell(element)
    }
}

fn with_beside(line: Element, other: Element) -> Element {
    let beside = Beside {
        gap: GAP,
        gap_below: 6.0,
        align_below: Align::Start,
    };
    row()
        .grow(1.0)
        .align_self(Align::Stretch)
        .arrange(Rc::new(beside))
        .child(line)
        .child(other)
}

// A scroll begins with a press too, and is over before this shows.
fn show_press_of_row(press: Signal<f32>, is_down: bool) {
    if is_down {
        animate(press, 1.0, (PRESS_SECONDS, Curve::EASE_IN));
    } else {
        show_press(press, false);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use aratu_ui::{Headless, text};

    use super::*;

    #[test]
    fn a_row_is_read_as_one_button() {
        let taps = Rc::new(Cell::new(0));
        let counted = Rc::clone(&taps);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let account = list_row("Account")
                .subtitle("ana@example.com")
                .trailing(text("Pro"))
                .chevron()
                .on_tap(move || counted.set(counted.get() + 1));
            column().fill().child(account).child(separator())
        });
        assert_eq!(app.read().len(), 1);
        app.tap("Account");
        assert_eq!(taps.get(), 1);
    }

    #[test]
    fn a_row_with_a_switch_is_one_switch() {
        let is_on = signal(false);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            column().fill().child(list_row("Wi-Fi").switch(is_on))
        });
        assert_eq!(app.read(), ["Wi-Fi"]);
        app.tap("Wi-Fi");
        assert!(is_on.get());
        app.tap_at(360.0, 26.0);
        app.settle();
        assert!(!is_on.get(), "a tap on the switch itself counts once");
        app.tap("Wi-Fi");
        app.settle();
        let row = app.find("Wi-Fi").expect("the row");
        assert_eq!(row.state.checked, Some(true));
    }
}

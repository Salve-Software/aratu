//! What a menu offers.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{
    Element, Icon, Ignorable, Insets, IntoProp, IntoText, Rgba, Signal, icon, row, signal,
};

use crate::button::show_press;
use crate::disabled::{Condition, Disabled};
use crate::text::body;
use crate::theme;

const CHECK: Icon = Icon::new(include_str!("../../icons/check.svg"));
pub(super) const ROW_HEIGHT: f32 = 46.0;

type Read<T> = Rc<dyn Fn() -> T>;

/// An item that is being described, for the `items` of a `menu`.
#[must_use]
#[derive(Clone)]
pub struct MenuItem {
    label: Read<String>,
    icon: Option<Icon>,
    is_danger: bool,
    is_checked: Option<Read<bool>>,
    is_disabled: Option<Read<bool>>,
    on_tap: Rc<RefCell<dyn FnMut()>>,
}

/// Something that a `menu` offers, with more to say of it than `Menu::item` takes.
pub fn menu_item<Kind, R: Ignorable>(
    label: impl IntoText<Kind>,
    mut on_tap: impl FnMut() -> R + 'static,
) -> MenuItem {
    MenuItem {
        label: label.into_text_reader().into(),
        icon: None,
        is_danger: false,
        is_checked: None,
        is_disabled: None,
        on_tap: Rc::new(RefCell::new(move || {
            on_tap();
        })),
    }
}

impl MenuItem {
    /// Shows an icon at the end of the item.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// For an item that deletes something, in the color for that.
    pub fn danger(mut self) -> Self {
        self.is_danger = true;
        self
    }

    /// Shows a check before the item while `checked` is true, for the one that is chosen.
    pub fn checked<Kind>(mut self, checked: impl IntoProp<bool, Kind>) -> Self {
        self.is_checked = Some(checked.into_reader().into());
        self
    }

    /// Takes no taps while `disabled` is true.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.is_disabled = Some(disabled.into_reader().into());
        self
    }

    pub(super) fn has_check(&self) -> bool {
        self.is_checked.is_some()
    }

    pub(super) fn offer_by_name(&self, element: Element) -> Element {
        let (label, item) = (Rc::clone(&self.label), self.clone());
        element.accessibility_action(move || label(), move || item.run())
    }

    fn run(&self) {
        let is_disabled = self.is_disabled.as_ref();
        if !is_disabled.is_some_and(|is_disabled| aratu_ui::untrack(&**is_disabled)) {
            (self.on_tap.borrow_mut())();
        }
    }

    pub(super) fn row(&self, is_open: Signal<bool>, has_checks: bool) -> Element {
        let (press, item) = (signal(0.0), self.clone());
        let condition = self.is_disabled.clone();
        let condition = condition.map(|read| Box::new(move || read()) as Condition);
        let disabled = Disabled::when(condition);
        let (stays, label) = (disabled.clone(), Rc::clone(&self.label));
        let color = if self.is_danger {
            theme::danger
        } else {
            theme::text
        };
        let label = body(move || label()).color(color).flex(1.0);
        let image = self.icon.map(|image| {
            let image = icon(image).font_size(20.0).color(color);
            disabled.fade(disabled.mute(image, color, theme::text))
        });
        let choose = move |_| {
            if is_open.get_untracked() {
                is_open.set(false);
                item.run();
            }
        };
        let element = row()
            .min_height(ROW_HEIGHT)
            .shrink(0.0)
            .center()
            .gap(12.0)
            .padding_edges(Insets::horizontal(16.0) + Insets::vertical(8.0))
            .background(move || theme::text().with_opacity(press.get() * 0.08))
            .on_press(move |is_down| show_press(press, is_down && !stays.is_now()))
            .on_tap_at(disabled.guard(choose))
            .children(has_checks.then(|| self.check()))
            .child(disabled.mute(label, color, theme::muted_text))
            .children(image);
        let element = disabled.tell(element);
        match self.is_checked.clone() {
            Some(is_checked) => element.accessibility_selected(move || is_checked()),
            None => element,
        }
    }

    fn check(&self) -> Element {
        let is_checked = self.is_checked.clone();
        let color = move || match &is_checked {
            Some(is_checked) if is_checked() => theme::accent(),
            _ => Rgba::TRANSPARENT,
        };
        icon(CHECK).font_size(18.0).color(color)
    }
}

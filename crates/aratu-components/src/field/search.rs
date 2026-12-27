//! What a field for a search has around its text: a magnifier, and a button that clears it.

use aratu_ui::{
    Element, HitTest, Icon, Insets, Phrase, Signal, Spring, Transition, column, icon, row, show,
    signal, text_scale,
};

use crate::button::{PRESSED_SHADE, show_press};
use crate::disabled::Disabled;
use crate::theme;

const MAGNIFIER: Icon = Icon::new(include_str!("../../icons/search.svg"));
const CLOSE: Icon = Icon::new(include_str!("../../icons/close.svg"));
const SIDE: f32 = 12.0;
const GAP: f32 = 8.0;
const ICON_SIZE: f32 = 20.0;
const LEAST_BUTTON: f32 = 44.0;
const CIRCLE_SIZE: f32 = 18.0;
const ROUND: f32 = 100.0;
const MOTION: Spring = Spring::new(5.0, 1.0);

fn padding() -> Insets {
    Insets {
        left: SIDE + ICON_SIZE * text_scale() + GAP,
        right: button_width(),
        ..Insets::vertical(11.0)
    }
}

pub(super) fn around(
    input: Element,
    value: Signal<String>,
    is_focused: Signal<bool>,
    disabled: &Disabled,
) -> Element {
    let glass = icon(MAGNIFIER)
        .font_size(ICON_SIZE)
        .color(theme::muted_text);
    let magnifier = row()
        .absolute()
        .left(SIDE)
        .top(0.0)
        .bottom(0.0)
        .center()
        .hit_test(HitTest::Nothing)
        .child(disabled.fade(glass));
    let stays = disabled.clone();
    let can_be_cleared = move || value.with(|value| !value.is_empty()) && !stays.holds();
    let clear = show(can_be_cleared, move || clear_button(value, is_focused));
    column()
        .shrink(0.0)
        .child(input.padding_edges(padding))
        .child(magnifier)
        .child(clear.absolute().right(0.0).top(0.0).bottom(0.0))
}

fn circle_size() -> f32 {
    CIRCLE_SIZE * text_scale()
}

fn button_width() -> f32 {
    LEAST_BUTTON.max(circle_size() + 2.0 * SIDE)
}

fn clear_button(value: Signal<String>, is_focused: Signal<bool>) -> Element {
    let press = signal(0.0);
    let circle = row()
        .width(circle_size)
        .height(circle_size)
        .center()
        .radius(ROUND)
        .background(move || theme::muted_text().mix(theme::text(), press.get() * PRESSED_SHADE))
        .child(icon(CLOSE).font_size(12.0).color(theme::field));
    let clear = move || {
        value.set(String::new());
        is_focused.set(true);
    };
    row()
        .width(button_width)
        .grow(1.0)
        .center()
        .on_press(move |is_down| show_press(press, is_down))
        .on_tap(clear)
        .accessibility_label(|| Phrase::ClearText.text())
        .child(circle)
        .transition(Transition::fade().scale(0.8).spring(MOTION))
}

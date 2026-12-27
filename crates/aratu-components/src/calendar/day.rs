//! A day of a calendar that shows more than its number, all of it on one canvas.

use aratu_ui::canvas::canvas;
use aratu_ui::{Date, Element, Memo, Rgba, Role, Signal, Weight, memo, number, text};

use super::choose;
use super::look::DayLook;
use crate::theme;

pub(super) const ROW_HEIGHT: f32 = 50.0;
pub(super) const MIDDLE: f32 = 19.0;
const MOST_GROWTH: f32 = 1.25;
pub(super) const PALE: f32 = 0.4;
const PALE_ON_A_COLOR: f32 = 0.55;

#[derive(Clone, Copy)]
pub(super) struct Day {
    pub(super) date: Date,
    pub(super) is_today: bool,
    pub(super) is_allowed: bool,
}

pub(super) fn looked_day(
    day: Day,
    look: Memo<DayLook>,
    selected: Option<Signal<Option<Date>>>,
) -> Element {
    let chosen = selected.map(|selected| memo(move || selected.get() == Some(day.date)));
    let is_chosen = move || chosen.is_some_and(Memo::get);
    let is_off = move || !day.is_allowed || look.with(|look| look.is_disabled);
    let weight = if day.is_today {
        Weight::BOLD
    } else {
        Weight::REGULAR
    };
    let number = text(number(day.date.day(), 0))
        .font_size(16.0)
        .max_text_scale(MOST_GROWTH)
        .weight(weight)
        .color(move || ink(look.with(|look| look.ground(is_chosen())), day, is_off()));
    let cell = canvas(move |canvas| look.with(|look| look.paint(canvas, is_chosen())))
        .flex(1.0)
        .center()
        .padding_bottom(ROW_HEIGHT - 2.0 * MIDDLE)
        .accessibility_value(move || look.with(DayLook::said))
        .accessibility_disabled(is_off)
        .child(number);
    let Some(selected) = selected else {
        return cell.accessibility_role(Role::Text);
    };
    let choose = move || {
        if !aratu_ui::untrack(is_off) {
            choose(selected, day.date);
        }
    };
    cell.on_tap(choose)
        .accessibility_role(Role::Button)
        .accessibility_selected(is_chosen)
}

fn ink(ground: Option<Rgba>, day: Day, is_off: bool) -> Rgba {
    let shown = theme::shown();
    let colors = shown.colors;
    match ground.map(theme::ink_over) {
        Some(ink) if is_off => ink.with_opacity(shown.seen_though_pale(PALE_ON_A_COLOR)),
        Some(ink) => ink,
        None if is_off => colors.muted_text.with_opacity(shown.seen_though_pale(PALE)),
        None if day.is_today => colors.accent,
        None => colors.text,
    }
}

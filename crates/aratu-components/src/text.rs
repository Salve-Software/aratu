//! Texts in the sizes and colors of the theme.

use aratu_ui::{Element, IntoText, Weight, text, text_scale};

use crate::theme;

/// The name of a screen.
#[track_caller]
pub fn title<Kind>(content: impl IntoText<Kind>) -> Element {
    text(content)
        .font_size(28.0)
        .bold()
        .color(theme::text)
        .accessibility_role(aratu_ui::Role::Header)
}

/// The name of a part of a screen.
#[track_caller]
pub fn heading<Kind>(content: impl IntoText<Kind>) -> Element {
    text(content)
        .font_size(18.0)
        .weight(Weight::SEMIBOLD)
        .color(theme::text)
        .accessibility_role(aratu_ui::Role::Header)
}

#[track_caller]
pub fn body<Kind>(content: impl IntoText<Kind>) -> Element {
    text(content).font_size(16.0).color(theme::text)
}

/// A small text that explains another element.
#[track_caller]
pub fn caption<Kind>(content: impl IntoText<Kind>) -> Element {
    text(content).font_size(13.0).color(theme::muted_text)
}

// The size of letters in a place that stays as wide as it is: they grow as the user asks for, up to `most`
// times. A text keeps the size that it was built with, so it has to be built again when this changes.
pub(crate) fn capped_size(size: f32, most: f32) -> f32 {
    size * (most / text_scale()).min(1.0)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Date, Headless, column, inspect_screen, signal};

    use super::*;
    use crate::{calendar, list_row, segmented, swipe_action, swipeable};

    fn cut_or_outside(width: f32, build: impl Fn() -> Element + 'static) -> Vec<String> {
        let page = move || column().fill().child(build());
        let mut app = Headless::new(width, 600.0, 1.0, page);
        app.set_text_scale(2.0);
        app.settle();
        app.drag([width - 20.0, 30.0], [width - 120.0, 30.0], 0.3);
        app.settle();
        let seen = inspect_screen(app.scene()).into_iter();
        let cut = seen.filter(|it| {
            let mut inks = it.looks.lines.iter().map(|line| line.ink);
            let is_outside = inks.any(|ink| ink.x < 0.0 || ink.x + ink.w > width);
            it.in_sight.is_some() && (it.cut_at.is_some() || is_outside)
        });
        cut.map(|it| it.text).collect()
    }

    #[test]
    fn labels_are_whole_in_a_place_that_does_not_grow_with_them() {
        let choice = || segmented(signal(0), ["Day", "Week", "Month"]).into();
        assert_eq!(cut_or_outside(256.0, choice), [""; 0]);
        let row = || {
            let remove = swipe_action("Remove", || {});
            swipeable(list_row("Santos")).trailing(remove).into()
        };
        assert_eq!(cut_or_outside(390.0, row), ["Santos"], "it is swiped away");
    }

    #[test]
    fn a_calendar_tells_its_month_year_and_weekdays_with_large_letters() {
        let day = || calendar(signal(Date::new(2026, 9, 15))).into();
        assert_eq!(cut_or_outside(326.0, day), [""; 0]);
    }
}

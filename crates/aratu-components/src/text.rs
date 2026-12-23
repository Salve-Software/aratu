//! Texts in the sizes and colors of the theme.

use aratu_ui::{Element, IntoProp, Weight, text};

use crate::theme;

/// The name of a screen.
#[track_caller]
pub fn title<Kind>(content: impl IntoProp<String, Kind>) -> Element {
    text(content)
        .font_size(28.0)
        .bold()
        .color(theme::text)
        .accessibility_role(aratu_ui::Role::Header)
}

/// The name of a part of a screen.
#[track_caller]
pub fn heading<Kind>(content: impl IntoProp<String, Kind>) -> Element {
    text(content)
        .font_size(18.0)
        .weight(Weight::SEMIBOLD)
        .color(theme::text)
        .accessibility_role(aratu_ui::Role::Header)
}

#[track_caller]
pub fn body<Kind>(content: impl IntoProp<String, Kind>) -> Element {
    text(content).font_size(16.0).color(theme::text)
}

/// A small text that explains another element.
#[track_caller]
pub fn caption<Kind>(content: impl IntoProp<String, Kind>) -> Element {
    text(content).font_size(13.0).color(theme::muted_text)
}

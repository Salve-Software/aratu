//! The colors and the button of the browser.

use aratu::{Element, Insets, Justify, Rgba, Weight, light_dark, row, text};

pub(crate) const ACCENT: Rgba = Rgba::hex(0x0d9488);
pub(crate) const DARK_BACKGROUND: Rgba = Rgba::hex(0x0f172a);

pub(crate) fn text_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x0f172a), Rgba::hex(0xe2e8f0))
}

pub(crate) fn muted_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x475569), Rgba::hex(0x94a3b8))
}

pub(crate) fn field_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0xe2e8f0), Rgba::hex(0x1e293b))
}

pub(crate) fn quiet_button(label: &'static str, on_tap: impl Fn() + 'static) -> Element {
    let label = text(label).font_size(17.0).weight(Weight::SEMIBOLD);
    row()
        .height(48.0)
        .shrink(0.0)
        .center()
        .justify(Justify::Center)
        .radius(12.0)
        .background(field_color())
        .on_tap(on_tap)
        .child(label.color(text_color()))
}

pub(crate) fn filled_button(label: &'static str, on_tap: impl Fn() + 'static) -> Element {
    let label = text(label).font_size(17.0).weight(Weight::SEMIBOLD);
    row()
        .height(48.0)
        .shrink(0.0)
        .center()
        .justify(Justify::Center)
        .padding_edges(Insets::horizontal(24.0))
        .radius(12.0)
        .background(ACCENT)
        .on_tap(on_tap)
        .child(label.color(Rgba::WHITE))
}

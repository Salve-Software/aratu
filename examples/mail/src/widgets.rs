//! Elements shared by the screens.

use aratu::{Element, Insets, Rgba, column, row, safe_area, signal, text, text_scale};

use crate::{ACCENT, BAR_COLOR, LINE_COLOR, MUTED_COLOR, PRESSED_ACCENT, content};

const AVATAR_SIZE: f32 = 44.0;
const AVATAR_COLORS: [Rgba; 6] = [
    Rgba::hex(0xdc2626),
    Rgba::hex(0xd97706),
    Rgba::hex(0x059669),
    Rgba::hex(0x0891b2),
    Rgba::hex(0x7c3aed),
    Rgba::hex(0xdb2777),
];

pub(crate) fn separator() -> Element {
    row().height(1.0).background(LINE_COLOR)
}

pub(crate) fn toolbar(leading: Element, trailing: Element) -> Element {
    let buttons = row()
        .min_height(48.0)
        .padding_edges(Insets::horizontal(8.0))
        .center()
        .child(leading)
        .child(row().grow(1.0))
        .child(trailing);
    column()
        .background(BAR_COLOR)
        .padding_edges(|| Insets {
            bottom: 0.0,
            ..safe_area()
        })
        .child(buttons)
        .child(separator())
}

pub(crate) fn button(
    labels: impl IntoIterator<Item = Element>,
    is_highlighted: impl Fn() -> bool + Copy + 'static,
    on_tap: impl FnMut() + 'static,
) -> Element {
    let is_pressed = signal(false);
    let color = move || {
        if is_pressed.get() {
            PRESSED_ACCENT
        } else if is_highlighted() {
            ACCENT
        } else {
            MUTED_COLOR
        }
    };
    row()
        .min_width(44.0)
        .min_height(44.0)
        .padding(8.0)
        .center()
        .on_press(move |pressed| is_pressed.set(pressed))
        .on_tap(on_tap)
        .children(labels.into_iter().map(|label| label.color(color)))
}

pub(crate) fn button_label(label: &str) -> Element {
    text(label).font_size(17.0)
}

pub(crate) fn side_insets(padding: f32) -> Insets {
    let Insets { left, right, .. } = safe_area();
    Insets::left(left) + Insets::right(right) + Insets::horizontal(padding)
}

pub(crate) fn avatar(index: impl Fn() -> usize + Copy + 'static) -> Element {
    let initials = text(move || content::initials(index()))
        .font_size(16.0)
        .bold()
        .color(Rgba::WHITE)
        .scale(|| 1.0 / text_scale());
    row()
        .size(AVATAR_SIZE, AVATAR_SIZE)
        .radius(AVATAR_SIZE / 2.0)
        .background(move || AVATAR_COLORS[index() % AVATAR_COLORS.len()])
        .center()
        .child(initials)
}

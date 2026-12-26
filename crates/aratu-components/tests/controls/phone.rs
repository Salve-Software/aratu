//! The phones that the components are looked at on.

use aratu_components::{Theme, theme};
use aratu_ui::{Element, Headless, Insets};

const LARGEST_TEXT: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Phone {
    pub(crate) name: &'static str,
    pub(crate) size: [f32; 2],
    pub(crate) top: f32,
    pub(crate) bottom: f32,
    pub(crate) keyboard: f32,
}

pub(crate) const SMALL: Phone = Phone {
    name: "320",
    size: [320.0, 568.0],
    top: 20.0,
    bottom: 0.0,
    keyboard: 253.0,
};
pub(crate) const USUAL: Phone = Phone {
    name: "390",
    size: [390.0, 844.0],
    top: 59.0,
    bottom: 34.0,
    keyboard: 336.0,
};

pub(crate) fn open(phone: Phone, root: impl FnOnce() -> Element + 'static) -> Headless {
    aratu_components::set_theme(Theme::default());
    let [width, height] = phone.size;
    let mut app = Headless::new(width, height, 3.0, move || {
        root().background(theme::background)
    });
    app.set_safe_area(Insets {
        top: phone.top,
        bottom: phone.bottom,
        ..Insets::default()
    });
    app.set_keyboard(phone.keyboard);
    app
}

// As in an app that does not raise `largest_text`.
pub(crate) fn enlarge(app: &mut Headless, scale: f32) {
    app.set_text_scale(scale.min(LARGEST_TEXT));
}

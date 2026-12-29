//! The colors and shapes of the components. The functions named after colors are reactive, and
//! can be given wherever an element takes a color.

mod contrast;

use std::sync::Once;

use aratu_ui::images::{Carried, carry_to_pictures};
use aratu_ui::{
    Appearance, Config, Element, Rgba, Scheme, Signal, prefers_more_contrast, reading, scheme,
    signal, unowned, untrack,
};

use contrast::{LEAST_OF_TEXT, contrast, strong};

/// The colors for one appearance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub background: Rgba,
    pub surface: Rgba,
    pub field: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub muted_text: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub danger: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub light: Colors,
    pub dark: Colors,
    pub radius: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            light: Colors {
                background: Rgba::hex(0xf5f7f6),
                surface: Rgba::hex(0xffffff),
                field: Rgba::hex(0xe7ebe9),
                border: Rgba::hex(0xd8dedb),
                text: Rgba::hex(0x14201d),
                muted_text: Rgba::hex(0x5b6b66),
                accent: Rgba::hex(0x0f766e),
                on_accent: Rgba::hex(0xffffff),
                danger: Rgba::hex(0xc2372b),
            },
            dark: Colors {
                background: Rgba::hex(0x0d1211),
                surface: Rgba::hex(0x18201e),
                field: Rgba::hex(0x26302d),
                border: Rgba::hex(0x33403c),
                text: Rgba::hex(0xeaf0ee),
                muted_text: Rgba::hex(0x96a5a0),
                accent: Rgba::hex(0x35bfad),
                on_accent: Rgba::hex(0x05201c),
                danger: Rgba::hex(0xf1786c),
            },
            radius: 12.0,
        }
    }
}

impl Theme {
    /// Returns a `Config` with the colors of the theme behind the app, and in the texts and icons that
    /// have none of their own.
    pub fn config(&self) -> Config {
        Config {
            background: self.light.background,
            dark_background: Some(self.dark.background),
            text_color: Some(self.light.text),
            dark_text_color: Some(self.dark.text),
            ..Config::default()
        }
    }
}

thread_local! {
    static THEME: Signal<Theme> = unowned(|| signal(Theme::default()));
}

/// Changes the theme of every component. The mounted ones take its colors, and not its `radius`.
pub fn set_theme(theme: Theme) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| carry_to_pictures(carry));
    THEME.with(|current| current.set(theme));
}

fn carry() -> Carried {
    let theme = untrack(theme);
    Box::new(move || {
        THEME.with(|current| current.set(theme));
        Box::new(())
    })
}

/// Returns the current theme. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn theme() -> Theme {
    reading(|| THEME.with(|theme| theme.get()))
}

/// Returns the colors of the theme for the current appearance. For a user who asked for more contrast,
/// texts have at least 7:1 on the colors they are on, and borders 3:1, as WCAG has it. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn colors() -> Colors {
    shown().colors
}

#[derive(Clone, Copy)]
pub(crate) struct Shown {
    pub(crate) colors: Colors,
    filled_part_of_a_bar: Rgba,
    has_more_contrast: bool,
}

#[cfg_attr(debug_assertions, track_caller)]
pub(crate) fn shown() -> Shown {
    shown_in(theme(), scheme())
}

fn shown_in(theme: Theme, now: Scheme) -> Shown {
    let colors = match now.appearance {
        Appearance::Light => theme.light,
        Appearance::Dark => theme.dark,
    };
    if now.has_more_contrast {
        return strong(colors, now.appearance);
    }
    Shown {
        colors,
        filled_part_of_a_bar: colors.accent,
        has_more_contrast: false,
    }
}

// Of a text that has the least contrast there is, 7 to 1, it leaves 3 to 1.
const PALE_AND_SEEN: f32 = 0.65;

impl Shown {
    pub(crate) fn seen_instead_of(&self, usual: Rgba) -> Rgba {
        if self.has_more_contrast {
            self.colors.border
        } else {
            usual
        }
    }

    pub(crate) fn seen_though_pale(&self, usual: f32) -> f32 {
        if self.has_more_contrast {
            usual.max(PALE_AND_SEEN)
        } else {
            usual
        }
    }
}

#[cfg_attr(debug_assertions, track_caller)]
pub fn background() -> Rgba {
    colors().background
}

#[cfg_attr(debug_assertions, track_caller)]
pub fn surface() -> Rgba {
    colors().surface
}

#[cfg_attr(debug_assertions, track_caller)]
pub fn field() -> Rgba {
    colors().field
}

#[cfg_attr(debug_assertions, track_caller)]
pub fn border() -> Rgba {
    colors().border
}

#[cfg_attr(debug_assertions, track_caller)]
pub fn text() -> Rgba {
    colors().text
}

#[cfg_attr(debug_assertions, track_caller)]
pub fn muted_text() -> Rgba {
    colors().muted_text
}

#[cfg_attr(debug_assertions, track_caller)]
pub fn accent() -> Rgba {
    colors().accent
}

#[cfg_attr(debug_assertions, track_caller)]
pub fn on_accent() -> Rgba {
    colors().on_accent
}

#[cfg_attr(debug_assertions, track_caller)]
pub fn danger() -> Rgba {
    colors().danger
}

pub(crate) fn filled() -> Rgba {
    shown().filled_part_of_a_bar
}

pub(crate) fn trough() -> Rgba {
    let shown = shown();
    shown.seen_instead_of(shown.colors.field)
}

fn outline() -> Rgba {
    shown().seen_instead_of(Rgba::TRANSPARENT)
}

pub(crate) fn outlined_for_contrast(element: Element) -> Element {
    if untrack(prefers_more_contrast) {
        element.border(1.0, outline)
    } else {
        element
    }
}

// The ink of the theme on its own colors, and white or black on those that the app gives.
pub(crate) fn ink_on(color: Rgba) -> Rgba {
    let Shown {
        colors,
        has_more_contrast,
        ..
    } = shown();
    if has_more_contrast {
        return readable_on(color);
    }
    if [colors.accent, colors.danger].contains(&color) {
        return colors.on_accent;
    }
    let [red, green, blue, _] = color.0.map(u32::from);
    if red * 299 + green * 587 + blue * 114 < 128_000 {
        Rgba::WHITE
    } else {
        Rgba::BLACK
    }
}

pub(crate) fn readable_on(color: Rgba) -> Rgba {
    let colors = colors();
    if [colors.accent, colors.danger].contains(&color) {
        return colors.on_accent;
    }
    let [white, black] = [Rgba::WHITE, Rgba::BLACK].map(|ink| contrast(ink, color));
    if white >= black {
        Rgba::WHITE
    } else {
        Rgba::BLACK
    }
}

pub(crate) fn ink_over(color: Rgba) -> Rgba {
    let colors = colors();
    let ground = color.over(colors.surface);
    let is_own = [colors.accent, colors.danger].contains(&ground);
    if !is_own && contrast(colors.text, ground) >= READABLE {
        colors.text
    } else {
        readable_on(ground)
    }
}

const READABLE: f32 = 4.5;

// The accent of the other appearance is made for a ground like that, if the app gave it another.
pub(crate) fn accent_on_text() -> Rgba {
    let (theme, now) = (theme(), scheme());
    let there = match now.appearance {
        Appearance::Light => Appearance::Dark,
        Appearance::Dark => Appearance::Light,
    };
    let there = Scheme {
        appearance: there,
        ..now
    };
    let [colors, other] = [now, there].map(|scheme| shown_in(theme, scheme).colors);
    let least = if now.has_more_contrast {
        LEAST_OF_TEXT
    } else {
        READABLE
    };
    if contrast(other.accent, colors.text) >= least {
        other.accent
    } else {
        colors.background
    }
}

pub(crate) fn radius() -> f32 {
    aratu_ui::untrack(theme).radius
}

#[cfg(test)]
mod tests {
    use aratu_ui::images::picture;
    use aratu_ui::{Headless, column, row, spawn};

    use super::*;

    #[test]
    fn a_new_theme_changes_what_is_mounted() {
        let app = |scene: &Headless| {
            let layers = scene.scene().layers();
            layers[0]
                .quads
                .styles()
                .iter()
                .map(|style| style.fill)
                .next()
        };
        let mut running = Headless::new(100.0, 100.0, 1.0, || {
            row().size(50.0, 50.0).background(accent)
        });
        assert_eq!(app(&running), Some(Theme::default().light.accent));

        let blue = Rgba::rgb(0, 0, 255);
        let mut theme = Theme::default();
        theme.light.accent = blue;
        set_theme(theme);
        running.settle();
        assert_eq!(app(&running), Some(blue));
    }

    #[test]
    fn a_picture_has_the_theme_of_the_app() {
        let blue = Rgba::rgb(0, 0, 255);
        let mut theme = Theme::default();
        theme.light.accent = blue;
        set_theme(theme);
        let made = signal(None);
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            let mark = picture(4.0, || row().height(4.0).background(accent));
            spawn(async move { made.set(Some(mark.await)) });
            column()
        });
        app.settle();
        let made = made.get().expect("a picture");
        assert_eq!(made.pixels()[..4], blue.0);
    }
}

//! The colors and shapes of the components. The functions named after colors are reactive, and
//! can be given wherever an element takes a color.

use aratu_ui::{Appearance, Config, Rgba, Signal, appearance, reading, signal, unowned};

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
    THEME.with(|current| current.set(theme));
}

/// Returns the current theme. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn theme() -> Theme {
    reading(|| THEME.with(|theme| theme.get()))
}

/// Returns the colors of the theme for the current appearance. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn colors() -> Colors {
    let theme = theme();
    match appearance() {
        Appearance::Light => theme.light,
        Appearance::Dark => theme.dark,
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

// The ink of the theme on its own colors, and white or black on those that the app gives.
pub(crate) fn ink_on(color: Rgba) -> Rgba {
    let colors = colors();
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

const READABLE: f32 = 4.5;

// The accent of the other appearance is made for a ground like that, if the app gave it another.
pub(crate) fn accent_on_text() -> Rgba {
    let (theme, colors) = (theme(), colors());
    let other = match appearance() {
        Appearance::Light => theme.dark.accent,
        Appearance::Dark => theme.light.accent,
    };
    if contrast(other, colors.text) >= READABLE {
        other
    } else {
        colors.background
    }
}

fn contrast(one: Rgba, other: Rgba) -> f32 {
    let [one, other] = [one, other].map(luminance);
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

fn luminance(Rgba([red, green, blue, _]): Rgba) -> f32 {
    let linear = [red, green, blue].map(|channel| {
        let part = f32::from(channel) / 255.0;
        if part <= 0.040_45 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
}

pub(crate) fn radius() -> f32 {
    aratu_ui::untrack(theme).radius
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, row};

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
    fn a_contrast_goes_from_one_to_twenty_one() {
        assert_eq!(contrast(Rgba::WHITE, Rgba::BLACK).round(), 21.0);
        assert_eq!(contrast(Rgba::BLACK, Rgba::WHITE).round(), 21.0);
        assert!((contrast(Rgba::hex(0x0f766e), Rgba::hex(0x0f766e)) - 1.0).abs() < 0.001);
        let gray = contrast(Rgba::hex(0x767676), Rgba::WHITE);
        assert!((4.5..4.6).contains(&gray), "{gray}");
    }
}

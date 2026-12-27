//! The contrast of two colors, and the colors of any theme for a user who asked for more of it: by the
//! numbers of WCAG 2.2, for texts (1.4.6) and for what is no text (1.4.11).

use std::cell::Cell;

use aratu_ui::{Appearance, Rgba};

use super::{Colors, Shown};

pub(super) const LEAST_OF_TEXT: f32 = 7.0;
const LEAST_OF_SHAPES: f32 = 3.0;

thread_local! {
    static KNOWN: [Cell<Option<(Colors, Shown)>>; 2] = const { [const { Cell::new(None) }; 2] };
}

pub(super) fn strong(colors: Colors, appearance: Appearance) -> Shown {
    let at = usize::from(appearance == Appearance::Dark);
    let known = KNOWN.with(|known| known[at].get());
    if let Some((_, strong)) = known.filter(|(of, _)| *of == colors) {
        return strong;
    }
    let strong = strengthened(colors);
    KNOWN.with(|known| known[at].set(Some((colors, strong))));
    strong
}

// Each color goes toward the text until it is far enough from every ground that it is on.
fn strengthened(theme: Colors) -> Shown {
    let grounds = [theme.background, theme.surface, theme.field];
    let ink = ink_for(&grounds);
    let text = raised(theme.text, ink, &grounds, LEAST_OF_TEXT);
    let raise = |color, least| raised(color, text, &grounds, least);
    let accent = raise(theme.accent, LEAST_OF_TEXT);
    let danger = raise(theme.danger, LEAST_OF_TEXT);
    let border = raise(theme.border, LEAST_OF_SHAPES);
    let (fills, lines) = ([accent, danger], grounds.map(|ground| border.over(ground)));
    Shown {
        colors: Colors {
            text,
            border,
            accent,
            danger,
            muted_text: raise(theme.muted_text, LEAST_OF_TEXT),
            on_accent: raised(theme.on_accent, ink_for(&fills), &fills, LEAST_OF_TEXT),
            ..theme
        },
        filled_part_of_a_bar: raised(accent, ink, &lines, LEAST_OF_SHAPES),
        has_more_contrast: true,
    }
}

fn raised(color: Rgba, toward: Rgba, grounds: &[Rgba], least: f32) -> Rgba {
    let mut steps = (0..100_u8).map(|step| color.mix(toward, f32::from(step) / 100.0));
    let is_enough = |color: &Rgba| least_contrast(*color, grounds) >= least;
    steps.find(is_enough).unwrap_or(toward)
}

fn ink_for(grounds: &[Rgba]) -> Rgba {
    let [white, black] = [Rgba::WHITE, Rgba::BLACK].map(|ink| least_contrast(ink, grounds));
    if white >= black {
        Rgba::WHITE
    } else {
        Rgba::BLACK
    }
}

fn least_contrast(color: Rgba, grounds: &[Rgba]) -> f32 {
    let contrasts = grounds.iter().map(|ground| {
        let seen = color.over(*ground);
        contrast(seen, *ground)
    });
    contrasts.fold(f32::INFINITY, f32::min)
}

pub(super) fn contrast(one: Rgba, other: Rgba) -> f32 {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;

    #[test]
    fn a_contrast_goes_from_one_to_twenty_one() {
        assert_eq!(contrast(Rgba::WHITE, Rgba::BLACK).round(), 21.0);
        assert_eq!(contrast(Rgba::BLACK, Rgba::WHITE).round(), 21.0);
        assert!((contrast(Rgba::hex(0x0f766e), Rgba::hex(0x0f766e)) - 1.0).abs() < 0.001);
        let gray = contrast(Rgba::hex(0x767676), Rgba::WHITE);
        assert!((4.5..4.6).contains(&gray), "{gray}");
    }

    fn with_accent(accent: u32, on_accent: u32) -> [Colors; 2] {
        let Theme { light, dark, .. } = Theme::default();
        [light, dark].map(|colors| Colors {
            accent: Rgba::hex(accent),
            on_accent: Rgba::hex(on_accent),
            ..colors
        })
    }

    #[test]
    fn every_theme_has_texts_and_lines_that_are_seen() {
        let faint = Colors {
            background: Rgba::hex(0xfff8f0),
            surface: Rgba::hex(0xffffff),
            field: Rgba::hex(0xf4e6d8),
            border: Rgba::BLACK.with_opacity(0.08),
            text: Rgba::hex(0x8a7a6a),
            muted_text: Rgba::hex(0xc4b8ac),
            accent: Rgba::hex(0xffd60a),
            on_accent: Rgba::hex(0x000000),
            danger: Rgba::hex(0xff9f9f),
        };
        let Theme { light, dark, .. } = Theme::default();
        let blue = with_accent(0x007aff, 0xffffff);
        let yellow = with_accent(0xffd60a, 0x000000);
        let gray = with_accent(0x808080, 0x909090);
        for theme in [[light, dark], blue, yellow, gray]
            .concat()
            .into_iter()
            .chain([faint])
        {
            let Shown {
                colors,
                filled_part_of_a_bar: filled,
                ..
            } = strengthened(theme);
            let grounds = [colors.background, colors.surface, colors.field];
            assert_eq!(grounds, [theme.background, theme.surface, theme.field]);
            let texts = [colors.text, colors.muted_text, colors.accent, colors.danger];
            for text in texts {
                let least = least_contrast(text, &grounds);
                assert!(least >= LEAST_OF_TEXT, "{text:?} has {least} in {theme:?}");
            }
            for fill in [colors.accent, colors.danger] {
                let ink = contrast(colors.on_accent, fill);
                assert!(ink >= LEAST_OF_TEXT, "{ink} on {fill:?} in {theme:?}");
            }
            let line = least_contrast(colors.border, &grounds);
            assert!(line >= LEAST_OF_SHAPES, "a line has {line} in {theme:?}");
            let lines = grounds.map(|ground| colors.border.over(ground));
            let part = least_contrast(filled, &lines);
            assert!(part >= LEAST_OF_SHAPES, "a bar has {part} in {theme:?}");
        }
    }

    #[test]
    fn a_color_that_is_seen_already_stays() {
        let seen = Colors {
            background: Rgba::WHITE,
            surface: Rgba::WHITE,
            field: Rgba::hex(0xf0f0f0),
            border: Rgba::hex(0x606060),
            text: Rgba::BLACK,
            muted_text: Rgba::hex(0x303030),
            accent: Rgba::hex(0x003a8c),
            on_accent: Rgba::WHITE,
            danger: Rgba::hex(0x7a0000),
        };
        assert_eq!(strengthened(seen).colors, seen);
    }
}

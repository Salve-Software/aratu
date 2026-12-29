//! Eight colors that everybody can tell from each other, in an order that does not change.

use aratu_components::theme;
use aratu_ui::{Appearance, Rgba, appearance};

const MOST: usize = 8;
// They were searched for with the accent of the usual theme, which is the last here for one with another.
const LIGHT: [u32; 8] = [
    0xf36c1b, 0x2c29b5, 0xca68b9, 0x926601, 0x7063dd, 0x980937, 0x08aa65, 0x0f766e,
];
const DARK: [u32; 8] = [
    0xfe5c0d, 0x2f73f8, 0xbc36aa, 0xecb923, 0xc8b3fd, 0x955a44, 0x7aff9b, 0x35bfad,
];

// With all cones, and without each of the three kinds, by G. M. Machado and others (2009).
const KINDS_OF_SIGHT: [[[f32; 3]; 3]; 4] = [
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    [
        [0.152286, 1.052583, -0.204868],
        [0.114503, 0.786281, 0.099216],
        [-0.003882, -0.048116, 1.051998],
    ],
    [
        [0.367322, 0.860646, -0.227968],
        [0.280085, 0.672501, 0.047413],
        [-0.011820, 0.042940, 0.968881],
    ],
    [
        [1.255528, -0.076749, -0.178779],
        [-0.078411, 0.930809, 0.147602],
        [0.004733, 0.691367, 0.303900],
    ],
];
const LEAST_APART: f32 = 0.07;

pub(crate) fn nth(index: usize) -> Rgba {
    let accent = theme::accent();
    let others = match appearance() {
        Appearance::Light => LIGHT,
        Appearance::Dark => DARK,
    };
    let others = others.into_iter().map(Rgba::hex);
    let others = others.filter(|other| apart_for_everybody(*other, accent) >= LEAST_APART);
    let mut colors = std::iter::once(accent).chain(others).take(MOST);
    colors.nth(index).unwrap_or_else(theme::muted_text)
}

fn apart_for_everybody(one: Rgba, other: Rgba) -> f32 {
    let away = |sight: &[[f32; 3]; 3]| {
        let [one, other] = [one, other].map(|color| oklab(seen_by(sight, linear(color))));
        let squares = one
            .iter()
            .zip(other)
            .map(|(one, other)| (one - other).powi(2));
        squares.sum::<f32>().sqrt()
    };
    KINDS_OF_SIGHT.iter().map(away).fold(f32::MAX, f32::min)
}

fn linear(color: Rgba) -> [f32; 3] {
    let [red, green, blue, _] = color.0.map(|channel| f32::from(channel) / 255.0);
    [red, green, blue].map(|channel| {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn times(rows: &[[f32; 3]; 3], by: [f32; 3]) -> [f32; 3] {
    rows.map(|row| row.iter().zip(by).map(|(one, other)| one * other).sum())
}

fn seen_by(sight: &[[f32; 3]; 3], color: [f32; 3]) -> [f32; 3] {
    times(sight, color).map(|channel| channel.clamp(0.0, 1.0))
}

fn oklab(color: [f32; 3]) -> [f32; 3] {
    let cones = [
        [0.412_221_46, 0.536_332_55, 0.051_445_995],
        [0.211_903_5, 0.680_699_5, 0.107_396_96],
        [0.088_302_46, 0.281_718_85, 0.629_978_7],
    ];
    let lab = [
        [0.210_454_26, 0.793_617_8, -0.004_072_047],
        [1.977_998_5, -2.428_592_2, 0.450_593_7],
        [0.025_904_037, 0.782_771_77, -0.808_675_77],
    ];
    times(&lab, times(&cones, color).map(f32::cbrt))
}

#[cfg(test)]
mod tests {
    use aratu_components::{Theme, set_theme};
    use aratu_ui::untrack;

    use super::*;

    fn contrast(one: Rgba, other: Rgba) -> f32 {
        let [one, other] = [one, other].map(|color| {
            let [red, green, blue] = linear(color);
            0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05
        });
        one.max(other) / one.min(other)
    }

    #[test]
    fn everybody_can_tell_them_apart_and_see_them() {
        let theme = Theme::default();
        for (all, colors) in [(LIGHT, theme.light), (DARK, theme.dark)] {
            let all = all.map(Rgba::hex);
            assert_eq!(
                all[7], colors.accent,
                "they were searched for with this one"
            );
            for (at, one) in all.iter().enumerate() {
                assert!(contrast(*one, colors.surface) >= 2.95, "{one:?}");
                for other in &all[..at] {
                    let away = apart_for_everybody(*one, *other);
                    assert!(away >= LEAST_APART, "{one:?} and {other:?}: {away}");
                }
            }
        }
    }

    #[test]
    fn one_that_is_like_the_accent_is_left_out() {
        let colors = || untrack(|| (0..10).map(nth).collect::<Vec<_>>());
        let usual = colors();
        assert_eq!(usual[..2], [LIGHT[7], LIGHT[0]].map(Rgba::hex));
        assert_eq!((usual[8], usual[9]), (usual[8], untrack(theme::muted_text)));
        let mut theme = Theme::default();
        theme.light.accent = Rgba::hex(0xea6a20);
        set_theme(theme);
        let of_orange = colors();
        assert_eq!(
            of_orange[..3],
            [0xea6a20, LIGHT[1], LIGHT[2]].map(Rgba::hex)
        );
        assert_eq!(of_orange[7], Rgba::hex(LIGHT[7]));
        set_theme(Theme::default());
    }
}

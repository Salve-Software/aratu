//! The values of attributes: fractions, colors and transforms.

use crate::Affine;
use crate::numbers::{Reader, leading_number};

pub(super) fn parse_length(value: &str, whole: f32) -> Option<f32> {
    let length = leading_number(value)?;
    Some(if value.ends_with('%') {
        length / 100.0 * whole
    } else {
        length
    })
}

pub(super) fn parse_fraction(value: &str) -> Option<f32> {
    parse_length(value, 1.0)
}

pub(super) fn parse_reference(value: &str) -> Option<&str> {
    let (name, _) = value.strip_prefix("url(")?.split_once(')')?;
    name.trim_matches(['"', '\'', ' ']).strip_prefix('#')
}

pub(super) fn parse_dashes(value: &str) -> Vec<f32> {
    let lengths = value.split([',', ' ', '\n', '\t', '\r']);
    let lengths = lengths.filter(|length| !length.is_empty());
    let lengths = lengths.map(|length| leading_number(length).filter(|length| *length >= 0.0));
    lengths.collect::<Option<_>>().unwrap_or_default()
}

pub(super) fn parse_transform(value: &str) -> Affine {
    let mut map = Affine::default();
    for part in value.split(')') {
        let Some((name, numbers)) = part.split_once('(') else {
            continue;
        };
        let mut reader = Reader::new(numbers);
        let mut next = || reader.number();
        let step = match name.trim_matches([' ', ',', '\n', '\t', '\r']) {
            "translate" => next().map(|x| Affine::translate([x, next().unwrap_or(0.0)])),
            "scale" => next().map(|x| Affine([x, 0.0, 0.0, next().unwrap_or(x), 0.0, 0.0])),
            "rotate" => next().map(|degrees| {
                let (sin, cos) = degrees.to_radians().sin_cos();
                let turn = Affine([cos, sin, -sin, cos, 0.0, 0.0]);
                match (next(), next()) {
                    (Some(x), Some(y)) => Affine::translate([x, y])
                        .after(&turn)
                        .after(&Affine::translate([-x, -y])),
                    _ => turn,
                }
            }),
            "skewX" => next().map(|x| Affine([1.0, 0.0, x.to_radians().tan(), 1.0, 0.0, 0.0])),
            "skewY" => next().map(|y| Affine([1.0, y.to_radians().tan(), 0.0, 1.0, 0.0, 0.0])),
            "matrix" => reader.numbers().map(Affine),
            _ => None,
        };
        map = map.after(&step.unwrap_or_default());
    }
    map
}

const NAMED_COLORS: [(&str, [u8; 3]); 18] = [
    ("black", [0, 0, 0]),
    ("white", [255, 255, 255]),
    ("red", [255, 0, 0]),
    ("green", [0, 128, 0]),
    ("blue", [0, 0, 255]),
    ("yellow", [255, 255, 0]),
    ("orange", [255, 165, 0]),
    ("gray", [128, 128, 128]),
    ("grey", [128, 128, 128]),
    ("silver", [192, 192, 192]),
    ("maroon", [128, 0, 0]),
    ("purple", [128, 0, 128]),
    ("fuchsia", [255, 0, 255]),
    ("lime", [0, 255, 0]),
    ("olive", [128, 128, 0]),
    ("navy", [0, 0, 128]),
    ("teal", [0, 128, 128]),
    ("aqua", [0, 255, 255]),
];

pub(super) fn parse_color(value: &str) -> Option<[u8; 3]> {
    if let Some(digits) = value.strip_prefix('#') {
        let number = u32::from_str_radix(digits, 16).ok()?;
        return Some(match digits.len() {
            3 => [8, 4, 0].map(|shift| (number >> shift & 0xf) as u8 * 17),
            6 => [16, 8, 0].map(|shift| (number >> shift) as u8),
            8 => [24, 16, 8].map(|shift| (number >> shift) as u8),
            _ => return None,
        });
    }
    if let Some(parts) = value.strip_prefix("rgb(") {
        let parts: [f32; 3] = Reader::new(parts).numbers()?;
        return Some(parts.map(|part| part as u8));
    }
    let mut named = NAMED_COLORS.iter();
    let named = named.find(|(name, _)| value.eq_ignore_ascii_case(name));
    named.map(|(_, color)| *color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_is_written_in_many_ways() {
        for (written, color) in [
            ("#1af", [0x11, 0xaa, 0xff]),
            ("#102030", [16, 32, 48]),
            ("#10203080", [16, 32, 48]),
            ("rgb(1, 2,3)", [1, 2, 3]),
            ("Teal", [0, 128, 128]),
        ] {
            assert_eq!(parse_color(written), Some(color), "{written}");
        }
        for none in ["", "#12", "#zzz", "rgb(1,2)", "no color"] {
            assert_eq!(parse_color(none), None, "{none:?}");
        }
    }

    #[test]
    fn one_wrong_length_makes_a_line_solid() {
        assert_eq!(parse_dashes("4, 1.5 2px"), [4.0, 1.5, 2.0]);
        for solid in ["none", "", "4 -1", "4 x"] {
            assert_eq!(parse_dashes(solid), [], "{solid:?}");
        }
    }

    #[test]
    fn a_transform_goes_from_its_last_step_to_its_first() {
        let there = |map: &str, at| {
            parse_transform(map)
                .apply(at)
                .map(|side| (side * 1e3).round() / 1e3)
        };
        assert_eq!(there("translate(10) scale(2)", [1.0, 1.0]), [12.0, 2.0]);
        assert_eq!(there("rotate(90)", [1.0, 0.0]), [0.0, 1.0]);
        assert_eq!(there("rotate(180, 5 5)", [1.0, 0.0]), [9.0, 10.0]);
        assert_eq!(
            there("matrix(1 0 0 1 3 4),skewX(45)", [0.0, 1.0]),
            [4.0, 5.0]
        );
        assert_eq!(there("nonsense(1)", [1.0, 2.0]), [1.0, 2.0]);
    }
}

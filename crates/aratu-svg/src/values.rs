//! The values of attributes: lengths, fractions, references and transforms.

use aratu_vector::numbers::{Reader, leading_number};
use aratu_vector::{Affine, Point};

pub(super) fn parse_length(value: &str, whole: f32) -> Option<f32> {
    let length = leading_number(value)?;
    Some(if value.ends_with('%') {
        length / 100.0 * whole
    } else {
        length
    })
}

pub(super) fn diagonal([across, down]: Point) -> f32 {
    across.hypot(down) / std::f32::consts::SQRT_2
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

#[cfg(test)]
mod tests {
    use super::*;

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

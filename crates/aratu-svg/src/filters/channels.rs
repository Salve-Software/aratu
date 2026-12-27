//! What becomes of the channels of a color, by a matrix or one by one.

use aratu_vector::numbers::{Reader, leading_number};

use super::super::tags::Tag;

const KEPT: [[f32; 5]; 4] = [
    [1.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0, 0.0],
];

pub(super) fn color_matrix(tag: &Tag) -> Option<[[f32; 5]; 4]> {
    let mut values = Reader::new(tag.get("values").unwrap_or_default());
    match tag.get("type").unwrap_or("matrix") {
        "matrix" => {
            let mut rows = [[0.0; 5]; 4];
            for row in &mut rows {
                *row = values.numbers()?;
            }
            Some(rows)
        }
        "saturate" => Some(between(LIGHT, KEPT, values.number().unwrap_or(1.0))),
        "hueRotate" => Some(turned_hue(values.number().unwrap_or(0.0))),
        "luminanceToAlpha" => {
            let mut rows = [[0.0; 5]; 4];
            rows[3][..3].copy_from_slice(&[0.2125, 0.7154, 0.0721]);
            Some(rows)
        }
        _ => None,
    }
}

const LIGHT_OF: [f32; 5] = [0.213, 0.715, 0.072, 0.0, 0.0];
const LIGHT: [[f32; 5]; 4] = [LIGHT_OF, LIGHT_OF, LIGHT_OF, KEPT[3]];

fn between(from: [[f32; 5]; 4], to: [[f32; 5]; 4], part: f32) -> [[f32; 5]; 4] {
    std::array::from_fn(|row| {
        std::array::from_fn(|at| from[row][at] + part * (to[row][at] - from[row][at]))
    })
}

fn turned_hue(degrees: f32) -> [[f32; 5]; 4] {
    const ASIDE: [[f32; 3]; 3] = [
        [-0.213, -0.715, 0.928],
        [0.143, 0.140, -0.283],
        [-0.787, 0.715, 0.072],
    ];
    let (sin, cos) = degrees.to_radians().sin_cos();
    let mut rows = between(LIGHT, KEPT, cos);
    for (row, aside) in rows.iter_mut().zip(ASIDE) {
        for (value, aside) in row.iter_mut().zip(aside) {
            *value += sin * aside;
        }
    }
    rows[3] = KEPT[3];
    rows
}

pub(super) fn tables(functions: &[Tag]) -> [[u8; 256]; 4] {
    ["feFuncR", "feFuncG", "feFuncB", "feFuncA"].map(|name| {
        let function = functions.iter().rfind(|tag| tag.name == name);
        let of = function.map_or(Transfer::Kept, Transfer::read);
        std::array::from_fn(|value| {
            let made = of.at(value as f32 / 255.0).clamp(0.0, 1.0);
            (made * 255.0 + 0.5) as u8
        })
    })
}

enum Transfer {
    Kept,
    Steps(Vec<f32>),
    Between(Vec<f32>),
    Line([f32; 2]),
    Power([f32; 3]),
}

impl Transfer {
    fn read(tag: &Tag) -> Self {
        let number = |name, unless| tag.get(name).and_then(leading_number).unwrap_or(unless);
        let values = || {
            let mut reader = Reader::new(tag.get("tableValues").unwrap_or_default());
            std::iter::from_fn(|| reader.number()).collect::<Vec<_>>()
        };
        match tag.get("type").unwrap_or_default() {
            "table" => Self::Between(values()),
            "discrete" => Self::Steps(values()),
            "linear" => Self::Line([number("slope", 1.0), number("intercept", 0.0)]),
            "gamma" => {
                let names = [("amplitude", 1.0), ("exponent", 1.0), ("offset", 0.0)];
                Self::Power(names.map(|(name, unless)| number(name, unless)))
            }
            _ => Self::Kept,
        }
    }

    fn at(&self, value: f32) -> f32 {
        match self {
            Self::Steps(values) if !values.is_empty() => {
                let step = (value * values.len() as f32) as usize;
                values[step.min(values.len() - 1)]
            }
            Self::Between(values) if !values.is_empty() => {
                let at = value * (values.len() - 1) as f32;
                let (from, to) = (at.floor(), at.ceil());
                let [low, high] = [from, to].map(|at| values[at as usize]);
                low + (at - from) * (high - low)
            }
            Self::Kept | Self::Steps(_) | Self::Between(_) => value,
            Self::Line([slope, start]) => slope * value + start,
            Self::Power([by, power, start]) => by * value.powf(*power) + start,
        }
    }
}

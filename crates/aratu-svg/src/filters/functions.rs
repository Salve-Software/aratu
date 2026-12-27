//! The filters that CSS writes as functions, such as `drop-shadow(0 2px 4px #0004) blur(1px)`. They
//! show wherever they reach, and mix colors as these are written.

use aratu_vector::bounds::wider;
use aratu_vector::numbers::leading_number;
use aratu_vector::{Affine, Filter, Group, Step};

use super::super::colors::{CssColor, parse_color};
use super::super::style::PaintStyle;
use super::{BLACK, Steps, color_of};

pub(super) fn read(value: &str, group: &Group, style: &PaintStyle) -> Option<Filter> {
    let mut steps = Steps::new(style.map);
    for function in words(value) {
        let (name, inside) = function.strip_suffix(')')?.split_once('(')?;
        match name {
            "blur" => {
                let deviation = leading_number(inside).unwrap_or(0.0);
                let deviations = steps.deviations([deviation; 2]);
                steps.last = steps.push(Step::Blur(steps.last, deviations));
            }
            "drop-shadow" => {
                let ([right, down, deviation], color) = shadow(inside);
                let deviations = steps.deviations([deviation; 2]);
                let by = style.map.apply_to_way([right, down]);
                steps.last = steps.shadow(steps.last, by, deviations, color_of(color, 1.0));
            }
            _ => {}
        }
    }
    let bounds = group.bounds(&Affine::default())?;
    let mut filter = Filter {
        area: bounds,
        shown: steps.last,
        steps: steps.made,
        mixes_light: false,
    };
    filter.area = wider(bounds, filter.reach());
    Some(filter)
}

// What is in parentheses belongs to the word before them, as in `rgba(0, 0, 0, 0.3)`.
fn words(text: &str) -> Vec<&str> {
    let mut deep = 0;
    let parts = text.split(|letter: char| {
        deep += match letter {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        deep == 0 && letter.is_whitespace()
    });
    parts.filter(|word| !word.is_empty()).collect()
}

fn shadow(inside: &str) -> ([f32; 3], CssColor) {
    let (mut lengths, mut color) = (Vec::new(), BLACK);
    for word in words(inside) {
        match leading_number(word) {
            Some(length) => lengths.push(length),
            None => color = parse_color(word).unwrap_or(color),
        }
    }
    let length = |at: usize| lengths.get(at).copied().unwrap_or(0.0);
    ([length(0), length(1), length(2)], color)
}

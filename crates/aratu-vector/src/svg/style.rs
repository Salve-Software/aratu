//! How the shapes of an SVG look: what each tag inherits and what it sets.

use super::defined::Definitions;
use super::tags::Tag;
use super::values::{parse_dashes, parse_fraction, parse_transform};
use crate::numbers::leading_number;
use crate::{Affine, Cap, Join, Paint, PathCommand, Shape, Stroke};

#[derive(Clone, Debug)]
pub(super) struct PaintStyle {
    fill: Option<Paint>,
    line: Option<Paint>,
    stroke: Stroke,
    even_odd: bool,
    opacity: f32,
    fill_opacity: f32,
    line_opacity: f32,
    pub(super) hidden: bool,
    pub(super) map: Affine,
}

impl Default for PaintStyle {
    fn default() -> Self {
        Self {
            fill: Some(Paint::Color([0; 3])),
            line: None,
            stroke: Stroke::default(),
            even_odd: false,
            opacity: 1.0,
            fill_opacity: 1.0,
            line_opacity: 1.0,
            hidden: false,
            map: Affine::default(),
        }
    }
}

impl PaintStyle {
    pub(super) fn inherit<'a>(&self, tag: &Tag<'a>, defined: &Definitions<'a>) -> Self {
        let mut look = self.clone();
        for (name, value) in tag.attributes().chain(defined.styles(tag)) {
            look.set(name, value, defined);
        }
        look
    }

    fn set(&mut self, name: &str, value: &str, defined: &Definitions) {
        let share = || parse_fraction(value).unwrap_or(1.0);
        match name {
            "fill" => defined.parse_paint(value, &mut self.fill),
            "stroke" => defined.parse_paint(value, &mut self.line),
            "stroke-width" => {
                self.stroke.width = leading_number(value).unwrap_or(self.stroke.width);
            }
            "stroke-miterlimit" => {
                self.stroke.miter = leading_number(value).unwrap_or(self.stroke.miter);
            }
            "stroke-linecap" => {
                self.stroke.cap = match value {
                    "round" => Cap::Round,
                    "square" => Cap::Square,
                    _ => Cap::Butt,
                }
            }
            "stroke-linejoin" => {
                self.stroke.join = match value {
                    "round" => Join::Round,
                    "bevel" => Join::Bevel,
                    _ => Join::Miter,
                }
            }
            "stroke-dasharray" => self.stroke.dashes = parse_dashes(value),
            "stroke-dashoffset" => {
                self.stroke.dash_offset = leading_number(value).unwrap_or_default();
            }
            "fill-rule" => self.even_odd = value == "evenodd",
            "opacity" => self.opacity *= share(),
            "fill-opacity" => self.fill_opacity = share(),
            "stroke-opacity" => self.line_opacity = share(),
            "display" => self.hidden |= value == "none",
            "visibility" => self.hidden = value != "visible",
            "transform" => self.map = self.map.after(&parse_transform(value)),
            _ => {}
        }
    }

    pub(super) fn dash_count(&self, steps: &[PathCommand]) -> usize {
        self.line.map_or(0, |_| self.stroke.dash_count(steps))
    }

    pub(super) fn scale_dashes(&mut self, steps: &[PathCommand], path_length: f32) {
        if !self.stroke.dashes.is_empty() {
            self.stroke.scale_dashes(steps, path_length);
        }
    }

    pub(super) fn push_shapes(&self, steps: Vec<PathCommand>, shapes: &mut Vec<Shape>) {
        let mut add = |steps, paint, opacity: f32, stroke: Option<Stroke>| {
            let opacity = opacity * self.opacity;
            if opacity > 0.0 {
                shapes.push(Shape {
                    steps,
                    map: self.map,
                    even_odd: self.even_odd && stroke.is_none(),
                    stroke,
                    paint,
                    opacity,
                });
            }
        };
        match (self.fill, self.line) {
            (Some(fill), None) => add(steps, fill, self.fill_opacity, None),
            (fill, Some(line)) => {
                if let Some(fill) = fill {
                    add(steps.clone(), fill, self.fill_opacity, None);
                }
                add(steps, line, self.line_opacity, Some(self.stroke.clone()));
            }
            (None, None) => {}
        }
    }
}

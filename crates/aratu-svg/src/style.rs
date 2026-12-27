//! How the shapes of an SVG look: what each tag inherits and what it sets.

use aratu_vector::numbers::leading_number;
use aratu_vector::{
    Affine, Cap, Item, Join, Paint, PathCommand, Point, Shape, Stroke, fit_transform,
};

use super::defined::Definitions;
use super::tags::Tag;
use super::values::{parse_dashes, parse_fraction, parse_reference, parse_transform};
use super::{solid_box, view_box};

pub(super) struct Effects<'a> {
    pub opacity: f32,
    pub clip: Option<&'a str>,
    pub mask: Option<&'a str>,
    pub filter: Option<&'a str>,
    pub is_alpha_mask: bool,
    pub overflows: bool,
    pub window: Option<Shape>,
    pub map: Affine,
}

impl Effects<'_> {
    pub(super) fn is_none(&self) -> bool {
        let is_cut = self.clip.is_some() || self.mask.is_some() || self.window.is_some();
        self.opacity >= 1.0 && !is_cut && self.filter.is_none()
    }
}

#[derive(Clone, Debug)]
pub(super) struct PaintStyle {
    fill: Option<(Paint, f32)>,
    line: Option<(Paint, f32)>,
    stroke: Stroke,
    even_odd: bool,
    fill_opacity: f32,
    line_opacity: f32,
    is_clip: bool,
    is_clip_even_odd: bool,
    pub(super) hidden: bool,
    pub(super) map: Affine,
    pub(super) viewport: Point,
}

impl PaintStyle {
    pub(super) fn new(map: Affine, viewport: Point) -> Self {
        Self {
            fill: Some((Paint::Color([0; 3]), 1.0)),
            line: None,
            stroke: Stroke::default(),
            even_odd: false,
            fill_opacity: 1.0,
            line_opacity: 1.0,
            is_clip: false,
            is_clip_even_odd: false,
            hidden: false,
            map,
            viewport,
        }
    }

    pub(super) fn of_clip(map: Affine, viewport: Point) -> Self {
        Self {
            is_clip: true,
            ..Self::new(map, viewport)
        }
    }

    pub(super) fn enter(&mut self, tag: &Tag, corner: Point, size: Point) -> Shape {
        let window = solid_box(corner, size, self.map);
        self.map = self.map.after(&Affine::translate(corner));
        self.viewport = size;
        if let Some((origin, view_size)) = view_box(tag) {
            self.map = self.map.after(&fit_transform(origin, view_size, size));
            self.viewport = view_size;
        }
        window
    }

    pub(super) fn inherit<'a>(
        &self,
        tag: &Tag<'a>,
        defined: &Definitions<'a>,
    ) -> (Self, Effects<'a>) {
        let mut style = self.clone();
        let mut effects = Effects {
            opacity: 1.0,
            clip: None,
            mask: None,
            filter: None,
            is_alpha_mask: false,
            overflows: false,
            window: None,
            map: self.map,
        };
        for (name, value) in defined.attributes(tag) {
            match name {
                "opacity" if self.is_clip => {}
                "opacity" => effects.opacity = parse_fraction(value).unwrap_or(1.0),
                "clip-path" => effects.clip = parse_reference(value),
                "mask" => effects.mask = parse_reference(value),
                "filter" => effects.filter = Some(value).filter(|value| *value != "none"),
                "mask-type" => effects.is_alpha_mask = value == "alpha",
                "overflow" => effects.overflows = value == "visible",
                _ => style.set(name, value, defined),
            }
        }
        effects.map = style.map;
        (style, effects)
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
            "clip-rule" => self.is_clip_even_odd = value == "evenodd",
            "fill-opacity" => self.fill_opacity = share(),
            "stroke-opacity" => self.line_opacity = share(),
            "display" => self.hidden |= value == "none",
            "visibility" => self.hidden = value != "visible",
            "transform" => self.map = self.map.after(&parse_transform(value)),
            _ => {}
        }
    }

    pub(super) fn stroke_of(
        &self,
        steps: &[PathCommand],
        path_length: Option<f32>,
    ) -> Option<Stroke> {
        let line = self.line.filter(|_| !self.is_clip);
        let mut stroke = line.map(|_| self.stroke.clone())?;
        if let Some(path_length) = path_length.filter(|_| !stroke.dashes.is_empty()) {
            stroke.scale_dashes(steps, path_length);
        }
        Some(stroke)
    }

    pub(super) fn push_shapes(
        &self,
        steps: Vec<PathCommand>,
        stroke: Option<Stroke>,
        out: &mut Vec<Item>,
    ) {
        let mut add = |steps, (paint, alpha), opacity: f32, stroke: Option<Stroke>| {
            let opacity = opacity * alpha;
            if opacity > 0.0 {
                out.push(Item::Shape(Shape {
                    steps,
                    map: self.map,
                    even_odd: self.even_odd && stroke.is_none(),
                    stroke,
                    paint,
                    opacity,
                }));
            }
        };
        if self.is_clip {
            out.push(Item::Shape(Shape {
                steps,
                map: self.map,
                even_odd: self.is_clip_even_odd,
                stroke: None,
                paint: Paint::Ink,
                opacity: 1.0,
            }));
            return;
        }
        match (self.fill, self.line) {
            (Some(fill), None) => add(steps, fill, self.fill_opacity, None),
            (fill, Some(line)) => {
                if let Some(fill) = fill {
                    add(steps.clone(), fill, self.fill_opacity, None);
                }
                add(steps, line, self.line_opacity, stroke);
            }
            (None, None) => {}
        }
    }
}

//! What the shapes of an SVG name: colors, gradients by their `id`, and the looks of classes.

use std::cell::OnceCell;
use std::collections::HashMap;

use super::MAX_DEPTH;
use super::colors::{CssColor, parse_color};
use super::tags::{Kind, Tag, Tags};
use super::values::{parse_fraction, parse_reference, parse_transform};
use crate::numbers::leading_number;
use crate::{Affine, Color, ColorStops, Gradient, Paint, Point, Shader, Spread};

pub(super) struct Definitions<'a> {
    svg: &'a str,
    names: OnceCell<Names<'a>>,
    gradients: Vec<NamedTag<'a>>,
    gradients_by_id: HashMap<&'a str, usize>,
    rules: HashMap<&'a str, Vec<&'a str>>,
}

#[derive(Default)]
struct Names<'a> {
    by_id: HashMap<&'a str, Named<'a>>,
    parents: Vec<(Tag<'a>, Option<usize>)>,
}

#[derive(Clone)]
pub(super) struct Named<'a> {
    pub tag: Tag<'a>,
    pub rest: Tags<'a>,
    parent: Option<usize>,
}

struct NamedTag<'a> {
    tag: Tag<'a>,
    stops: Vec<Tag<'a>>,
}

impl<'a> Definitions<'a> {
    pub(super) fn read(svg: &'a str) -> Self {
        let mut defined = Self {
            svg,
            names: OnceCell::new(),
            gradients: Vec::new(),
            gradients_by_id: HashMap::new(),
            rules: HashMap::new(),
        };
        if svg.contains("Gradient") {
            for tag in Tags(svg).filter(|tag| tag.kind != Kind::Close) {
                match (tag.name, defined.gradients.last_mut()) {
                    ("linearGradient" | "radialGradient", _) => defined.add_gradient(tag),
                    ("stop", Some(last)) => last.stops.push(tag),
                    _ => {}
                }
            }
        }
        for sheet in svg.split("<style").skip(1) {
            let sheet = sheet.split_once('>').map_or("", |(_, sheet)| sheet);
            let sheet = sheet.split("</").next().unwrap_or_default();
            for (names, looks) in sheet.split('}').filter_map(|rule| rule.split_once('{')) {
                let classes = names.split(',').filter_map(|name| name.rsplit_once('.'));
                for (_, class) in classes {
                    defined.rules.entry(class.trim()).or_default().push(looks);
                }
            }
        }
        defined
    }

    fn add_gradient(&mut self, tag: Tag<'a>) {
        let id = tag.get("id").unwrap_or_default();
        let index = self.gradients.len();
        self.gradients_by_id.entry(id).or_insert(index);
        self.gradients.push(NamedTag {
            tag,
            stops: Vec::new(),
        });
    }

    pub(super) fn named(&self, id: &str) -> Option<Named<'a>> {
        self.names().by_id.get(id).cloned()
    }

    pub(super) fn tags_around(&self, named: &Named<'a>) -> Vec<Tag<'a>> {
        let parents = &self.names().parents;
        let first = named.parent.map(|parent| &parents[parent]);
        let up = std::iter::successors(first, |(_, parent)| Some(&parents[(*parent)?]));
        let mut around: Vec<_> = up.take(MAX_DEPTH as usize).map(|(tag, _)| *tag).collect();
        around.reverse();
        around
    }

    fn names(&self) -> &Names<'a> {
        self.names.get_or_init(|| {
            let mut names = Names::default();
            let mut tags = Tags(self.svg);
            let mut parent = None;
            while let Some(tag) = tags.next() {
                if tag.kind == Kind::Close {
                    parent = parent.and_then(|parent: usize| names.parents[parent].1);
                    continue;
                }
                if let Some(id) = tag.get("id") {
                    let rest = tags.clone();
                    names.by_id.entry(id).or_insert(Named { tag, rest, parent });
                }
                if tag.kind == Kind::Open {
                    names.parents.push((tag, parent));
                    parent = Some(names.parents.len() - 1);
                }
            }
            names
        })
    }

    pub(super) fn styles(&self, tag: &Tag<'a>) -> impl Iterator<Item = (&'a str, &'a str)> {
        let of_class = |class| {
            let rules = self.rules.get(class).into_iter().flatten();
            rules.flat_map(|looks| declarations(looks))
        };
        let own = tag.get("style").into_iter().flat_map(declarations);
        tag.classes().flat_map(of_class).chain(own)
    }

    pub(super) fn parse_paint(&self, value: &str, paint: &mut Option<(Paint, f32)>) {
        *paint = match value {
            "none" | "transparent" => None,
            "currentColor" | "currentcolor" => Some((Paint::Ink, 1.0)),
            _ if value.starts_with("url(") => {
                let name = parse_reference(value);
                let known = name.and_then(|name| self.gradients_by_id.get(name));
                known.map(|index| (Paint::Gradient(*index as u16), 1.0))
            }
            _ => match parse_color(value) {
                Some(color) => Some((Paint::Color(color.channels), color.alpha)),
                None => *paint,
            },
        };
    }

    pub(super) fn gradients(&self, size: Point) -> Vec<Gradient> {
        let gradients = self.gradients.iter();
        gradients.map(|named| self.gradient(named, size)).collect()
    }

    fn referenced<'s>(&'s self, named: &'s NamedTag<'a>) -> impl Iterator<Item = &'s NamedTag<'a>> {
        let next = |named: &&'s NamedTag<'a>| {
            let id = named.tag.get("href")?.strip_prefix('#')?;
            Some(&self.gradients[*self.gradients_by_id.get(id)?])
        };
        std::iter::successors(Some(named), next).take(8)
    }

    fn gradient(&self, named: &NamedTag<'a>, size: Point) -> Gradient {
        let attribute = |name| self.referenced(named).find_map(|named| named.tag.get(name));
        let of_box = attribute("gradientUnits") != Some("userSpaceOnUse");
        let place = |name, of: f32, unless: f32| {
            let whole = if of_box { 1.0 } else { of };
            let value = attribute(name).unwrap_or_default();
            if value.ends_with('%') {
                parse_fraction(value).unwrap_or(unless) * whole
            } else {
                leading_number(value).unwrap_or(unless * whole)
            }
        };
        let [across, down] = size;
        let diagonal = across.hypot(down) / std::f32::consts::SQRT_2;
        let stops = self.referenced(named).find(|named| !named.stops.is_empty());
        let mut line = ColorStops {
            stops: Vec::new(),
            spread: match attribute("spreadMethod") {
                Some("repeat") => Spread::Repeat,
                Some("reflect") => Spread::Reflect,
                _ => Spread::Pad,
            },
        };
        for stop in stops.into_iter().flat_map(|named| &named.stops) {
            let (at, color) = self.parse_stop(stop);
            let before = line.stops.last().map_or(0.0, |(at, _)| *at);
            line.stops.push((at.clamp(before, 1.0), color));
        }
        let last = line.stops.last().map_or([0.0; 4], |(_, color)| *color);
        let shader = if named.tag.name == "linearGradient" {
            let from = [place("x1", across, 0.0), place("y1", down, 0.0)];
            let to = [place("x2", across, 1.0), place("y2", down, 0.0)];
            Shader::linear(from, to, line)
        } else {
            let center = [place("cx", across, 0.5), place("cy", down, 0.5)];
            let focus = |name, of, center| attribute(name).map_or(center, |_| place(name, of, 0.5));
            let focus = [focus("fx", across, center[0]), focus("fy", down, center[1])];
            let radius = place("r", diagonal, 0.5);
            (radius > 0.0).then(|| Shader::Radial {
                circles: [(focus, place("fr", diagonal, 0.0)), (center, radius)],
                line,
            })
        };
        Gradient {
            shader: shader.unwrap_or(Shader::Solid(last)),
            map: attribute("gradientTransform").map_or_else(Affine::default, parse_transform),
            of_box,
        }
    }

    fn parse_stop(&self, stop: &Tag<'a>) -> (f32, Color) {
        let (mut at, mut alpha) = (0.0, 1.0);
        let mut color = CssColor {
            channels: [0; 3],
            alpha: 1.0,
        };
        for (name, value) in stop.attributes().chain(self.styles(stop)) {
            match name {
                "offset" => at = parse_fraction(value).unwrap_or(at),
                "stop-color" => color = parse_color(value).unwrap_or(color),
                "stop-opacity" => alpha = parse_fraction(value).unwrap_or(alpha),
                _ => {}
            }
        }
        let alpha = alpha * color.alpha;
        let channels = color.channels.map(f32::from);
        let [red, green, blue] = channels.map(|channel| channel / 255.0 * alpha);
        (at, [red, green, blue, alpha])
    }
}

fn declarations(style: &str) -> impl Iterator<Item = (&str, &str)> {
    let parts = style.split(';').filter_map(|part| part.split_once(':'));
    parts.map(|(name, value)| (name.trim(), value.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_knows_the_ones_around_it() {
        let svg = "<svg><a/><g><mask id='one'></mask></g><b></b><c><d><i id='two'/></d></c></svg>";
        let defined = Definitions::read(svg);
        let around = |id| {
            let named = defined.named(id).expect("a tag");
            let around = defined.tags_around(&named).into_iter();
            around.map(|tag| tag.name).collect::<Vec<_>>()
        };
        assert_eq!(around("one"), ["svg", "g"]);
        assert_eq!(around("two"), ["svg", "c", "d"]);
    }

    #[test]
    fn a_gradient_that_names_itself_has_an_end() {
        let svg = "<radialGradient id='a' href='#b' r='0'/><radialGradient id='b' href='#a'/>";
        let gradients = Definitions::read(svg).gradients([9.0; 2]);
        let shaders = gradients.into_iter().map(|gradient| gradient.shader);
        let none = [Shader::Solid([0.0; 4]), Shader::Solid([0.0; 4])];
        assert!(shaders.eq(none), "neither has a radius nor a stop");
    }
}

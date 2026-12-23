//! What the shapes of an SVG name: colors, gradients by their `id`, and the looks of classes.

use std::cell::OnceCell;
use std::collections::HashMap;

use super::tags::{Kind, Tag, Tags};
use super::{Gradient, Paint, parse_fraction, parse_transform};
use crate::numbers::{Reader, leading_number};
use crate::{Affine, Color, ColorStops, Point, Shader, Spread};

pub(super) struct Definitions<'a> {
    svg: &'a str,
    tags: OnceCell<HashMap<&'a str, (Tag<'a>, Tags<'a>)>>,
    gradients: Vec<NamedTag<'a>>,
    gradients_by_id: HashMap<&'a str, usize>,
    rules: HashMap<&'a str, Vec<&'a str>>,
}

struct NamedTag<'a> {
    tag: Tag<'a>,
    stops: Vec<Tag<'a>>,
}

impl<'a> Definitions<'a> {
    pub(super) fn read(svg: &'a str) -> Self {
        let mut defined = Self {
            svg,
            tags: OnceCell::new(),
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

    pub(super) fn tag(&self, id: &str) -> Option<(Tag<'a>, Tags<'a>)> {
        let tags = self.tags.get_or_init(|| {
            let mut by_id = HashMap::new();
            let mut tags = Tags(self.svg);
            while let Some(tag) = tags.next() {
                if let Some(id) = tag.get("id").filter(|_| tag.kind != Kind::Close) {
                    by_id.entry(id).or_insert_with(|| (tag, tags.clone()));
                }
            }
            by_id
        });
        tags.get(id).cloned()
    }

    pub(super) fn styles(&self, tag: &Tag<'a>) -> impl Iterator<Item = (&'a str, &'a str)> {
        let of_class = |class| {
            let rules = self.rules.get(class).into_iter().flatten();
            rules.flat_map(|looks| declarations(looks))
        };
        let own = tag.get("style").into_iter().flat_map(declarations);
        tag.classes().flat_map(of_class).chain(own)
    }

    pub(super) fn parse_paint(&self, value: &str, paint: &mut Option<Paint>) {
        *paint = match value {
            "none" | "transparent" => None,
            "currentColor" | "currentcolor" => Some(Paint::Ink),
            _ => match value
                .strip_prefix("url(")
                .and_then(|name| name.split(')').next())
            {
                Some(name) => {
                    let name = name.trim_matches(['"', '\'', ' ', '#']);
                    let known = self.gradients_by_id.get(name);
                    known.map(|index| Paint::Gradient(*index as u16))
                }
                None => parse_color(value).map(Paint::Color).or(*paint),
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
        let (mut at, mut color, mut alpha) = (0.0, [0; 3], 1.0);
        for (name, value) in stop.attributes().chain(self.styles(stop)) {
            match name {
                "offset" => at = parse_fraction(value).unwrap_or(at),
                "stop-color" => color = parse_color(value).unwrap_or(color),
                "stop-opacity" => alpha = parse_fraction(value).unwrap_or(alpha),
                _ => {}
            }
        }
        let [red, green, blue] = color.map(|channel| f32::from(channel) / 255.0 * alpha);
        (at, [red, green, blue, alpha])
    }
}

fn declarations(style: &str) -> impl Iterator<Item = (&str, &str)> {
    let parts = style.split(';').filter_map(|part| part.split_once(':'));
    parts.map(|(name, value)| (name.trim(), value.trim()))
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

fn parse_color(value: &str) -> Option<[u8; 3]> {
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
    fn a_gradient_that_names_itself_has_an_end() {
        let svg = "<radialGradient id='a' href='#b' r='0'/><radialGradient id='b' href='#a'/>";
        let gradients = Definitions::read(svg).gradients([9.0; 2]);
        let shaders = gradients.into_iter().map(|gradient| gradient.shader);
        let none = [Shader::Solid([0.0; 4]), Shader::Solid([0.0; 4])];
        assert!(shaders.eq(none), "neither has a radius nor a stop");
    }
}

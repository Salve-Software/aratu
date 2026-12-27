//! Reads what is done to the pixels of a group: a `<filter>`, or the functions of CSS.

mod channels;
mod functions;
#[cfg(test)]
mod tests;

use aratu_vector::numbers::{Reader, leading_number};
use aratu_vector::{
    Affine, Blend, Color, Combine, Filter, Group, Item, Point, Share, Source, Step,
};

use super::SvgReader;
use super::colors::{CssColor, parse_color};
use super::defined::{Definitions, Named};
use super::stencils::{region, units};
use super::style::PaintStyle;
use super::tags::{Kind, Tag, Tags};
use super::values::{parse_fraction, parse_reference};
use channels::{color_matrix, tables};

const MOST_STEPS: usize = 64;
const BLACK: CssColor = CssColor {
    channels: [0; 3],
    alpha: 1.0,
};

struct Steps<'a> {
    made: Vec<Step>,
    named: Vec<(&'a str, Source)>,
    last: Source,
    map: Affine,
}

impl<'a> SvgReader<'a> {
    pub(super) fn filter(&mut self, group: &mut Group, value: &str, style: &PaintStyle, deep: u32) {
        let filter = match parse_reference(value) {
            Some(name) => match self.definition(name, "filter", deep) {
                Some(named) => self.read_filter(named, group, style),
                None => return,
            },
            None => functions::read(value, group, style),
        };
        let Some(filter) = filter else {
            return group.items.clear();
        };
        let items = std::mem::take(&mut group.items);
        group.items.push(Item::Group(Group {
            filter: Some(Box::new(filter)),
            ..Group::new(items)
        }));
    }

    fn read_filter(&self, named: Named<'a>, group: &Group, style: &PaintStyle) -> Option<Filter> {
        let Named { tag, mut rest, .. } = named;
        let area = region(&tag, "filterUnits", style, group)?;
        let area = area.bounds(&Affine::default())?;
        let is_of_box = tag.get("primitiveUnits") == Some("objectBoundingBox");
        let mut steps = Steps::new(units(is_of_box, &style.map, group)?);
        let mut mixes_light = !says_srgb(&self.defined, &tag);
        let mut is_empty = true;
        while tag.kind == Kind::Open
            && let Some(step) = rest.next().filter(|step| step.kind != Kind::Close)
        {
            is_empty = false;
            mixes_light &= !says_srgb(&self.defined, &step);
            steps.read(&self.defined, &step, &mut rest);
        }
        (!is_empty).then_some(Filter {
            area,
            shown: steps.last,
            steps: steps.made,
            mixes_light,
        })
    }
}

fn says_srgb<'a>(defined: &Definitions<'a>, tag: &Tag<'a>) -> bool {
    let mut all = defined.attributes(tag);
    all.any(|(name, value)| name == "color-interpolation-filters" && value == "sRGB")
}

impl<'a> Steps<'a> {
    fn new(map: Affine) -> Self {
        Self {
            made: Vec::new(),
            named: Vec::new(),
            last: Source::Picture,
            map,
        }
    }

    fn push(&mut self, step: Step) -> Source {
        if self.made.len() < MOST_STEPS {
            self.made.push(step);
        }
        Source::Step((self.made.len() - 1) as u8)
    }

    fn source(&self, name: Option<&str>) -> Source {
        match name {
            Some("SourceGraphic" | "FillPaint" | "StrokePaint") => Source::Picture,
            Some("SourceAlpha") => Source::Shape,
            Some("BackgroundImage" | "BackgroundAlpha") => Source::Nothing,
            Some(name) => {
                let named = self.named.iter().rfind(|(known, _)| *known == name);
                named.map_or(self.last, |(_, source)| *source)
            }
            None => self.last,
        }
    }

    fn deviations(&self, [x, y]: Point) -> Point {
        let [across, down] = self.map.stretch();
        [x.max(0.0) * across, y.max(0.0) * down]
    }

    fn read(&mut self, defined: &Definitions<'a>, tag: &Tag<'a>, rest: &mut Tags<'a>) {
        let one = self.source(tag.get("in"));
        let number = |name| tag.get(name).and_then(leading_number).unwrap_or(0.0);
        let offset = [number("dx"), number("dy")];
        let mut inside = Vec::new();
        if tag.kind == Kind::Open {
            read_inside(rest, &mut inside);
        }
        self.last = match tag.name {
            "feFlood" => self.push(Step::Flood(flood_color(defined, tag))),
            "feOffset" => self.push(Step::Move(one, self.map.apply_to_way(offset))),
            "feGaussianBlur" => self.push(Step::Blur(
                one,
                self.deviations(pair(tag, "stdDeviation", 0.0)),
            )),
            "feDropShadow" => {
                let deviations = self.deviations(pair(tag, "stdDeviation", 2.0));
                let offset = [("dx", 2.0), ("dy", 2.0)]
                    .map(|(name, unless)| tag.get(name).and_then(leading_number).unwrap_or(unless));
                let offset = self.map.apply_to_way(offset);
                self.shadow(one, offset, deviations, flood_color(defined, tag))
            }
            "feMorphology" => {
                let [across, down] = self.deviations(pair(tag, "radius", 0.0));
                let by = if tag.get("operator") == Some("dilate") {
                    [across, down]
                } else {
                    [-across, -down]
                };
                self.push(Step::Grow(one, by))
            }
            "feColorMatrix" => match color_matrix(tag) {
                Some(rows) => self.push(Step::Matrix(one, Box::new(rows))),
                None => one,
            },
            "feComponentTransfer" => self.push(Step::Tables(one, Box::new(tables(&inside)))),
            "feComposite" => {
                let how = combine(tag, ["k1", "k2", "k3", "k4"].map(number));
                self.push(Step::Combine(how, [one, self.source(tag.get("in2"))]))
            }
            "feBlend" => {
                let both = [one, self.source(tag.get("in2"))];
                self.push(match blend(tag.get("mode").unwrap_or_default()) {
                    Some(how) => Step::Blend(how, both),
                    None => Step::Combine(Combine::OVER, both),
                })
            }
            "feMerge" => {
                let nodes = inside.iter().filter(|tag| tag.name == "feMergeNode");
                let sources: Vec<Source> = nodes.map(|node| self.source(node.get("in"))).collect();
                let over = |under, above| self.push(Step::Combine(Combine::OVER, [above, under]));
                sources.into_iter().reduce(over).unwrap_or(Source::Nothing)
            }
            _ => one,
        };
        if let Some(name) = tag.get("result") {
            self.named.push((name, self.last));
        }
    }

    fn shadow(&mut self, of: Source, by: Point, deviations: Point, color: Color) -> Source {
        let shape = if of == Source::Picture {
            Source::Shape
        } else {
            of
        };
        let blurred = self.push(Step::Blur(shape, deviations));
        let moved = self.push(Step::Move(blurred, by));
        let [red, green, blue, alpha] = color;
        let plain = |channel: f32| [0.0, 0.0, 0.0, 0.0, channel / alpha.max(f32::EPSILON)];
        let rows = [
            plain(red),
            plain(green),
            plain(blue),
            [0.0, 0.0, 0.0, alpha, 0.0],
        ];
        let shadow = self.push(Step::Matrix(moved, Box::new(rows)));
        self.push(Step::Combine(Combine::OVER, [of, shadow]))
    }
}

fn read_inside<'a>(rest: &mut Tags<'a>, inside: &mut Vec<Tag<'a>>) {
    while let Some(tag) = rest.next().filter(|tag| tag.kind != Kind::Close) {
        tag.skip_children(rest);
        inside.push(tag);
    }
}

fn pair(tag: &Tag, name: &str, unless: f32) -> Point {
    let mut numbers = Reader::new(tag.get(name).unwrap_or_default());
    let first = numbers.number().unwrap_or(unless);
    [first, numbers.number().unwrap_or(first)]
}

fn flood_color<'a>(defined: &Definitions<'a>, tag: &Tag<'a>) -> Color {
    let (mut color, mut opacity) = (BLACK, 1.0);
    for (name, value) in defined.attributes(tag) {
        match name {
            "flood-color" => color = parse_color(value).unwrap_or(color),
            "flood-opacity" => opacity = parse_fraction(value).unwrap_or(opacity),
            _ => {}
        }
    }
    color_of(color, opacity)
}

fn color_of(color: CssColor, opacity: f32) -> Color {
    let alpha = (color.alpha * opacity).clamp(0.0, 1.0);
    let [red, green, blue] = color
        .channels
        .map(|channel| f32::from(channel) / 255.0 * alpha);
    [red, green, blue, alpha]
}

fn combine(tag: &Tag, numbers: [f32; 4]) -> Combine {
    Combine::Shares(match tag.get("operator").unwrap_or_default() {
        "in" => [Share::Covered, Share::None],
        "out" => [Share::Uncovered, Share::None],
        "atop" => [Share::Covered, Share::Uncovered],
        "xor" => [Share::Uncovered, Share::Uncovered],
        "lighter" => [Share::All, Share::All],
        "arithmetic" => return Combine::Arithmetic(numbers),
        _ => return Combine::OVER,
    })
}

fn blend(mode: &str) -> Option<Blend> {
    Some(match mode {
        "multiply" => Blend::Multiply,
        "screen" => Blend::Screen,
        "darken" => Blend::Darken,
        "lighten" => Blend::Lighten,
        "overlay" => Blend::Overlay,
        "hard-light" => Blend::HardLight,
        "soft-light" => Blend::SoftLight,
        "color-dodge" => Blend::Dodge,
        "color-burn" => Blend::Burn,
        "difference" => Blend::Difference,
        "exclusion" => Blend::Exclusion,
        _ => return None,
    })
}

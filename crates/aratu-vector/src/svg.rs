//! The part of SVG that icons and drawings are made of: shapes, filled and stroked, in groups.

use crate::numbers::{Reader, first};
use crate::path::{ellipse, rectangle};
use crate::raster::TOLERANCE;
use crate::{Affine, Cap, Join, Point, Rasterizer, Step, Stroke, read_path, stroke};

/// Shapes one over the other, in a box from `origin`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub origin: Point,
    pub size: Point,
    pub shapes: Vec<Shape>,
}

/// A path that is filled, or drawn along with a line, in the units `map` takes to the drawing's.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub steps: Vec<Step>,
    pub map: Affine,
    pub stroke: Option<Stroke>,
    pub even_odd: bool,
    pub paint: Paint,
    pub opacity: f32,
}

/// What a shape is in: the color of the text around it, or one of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Ink,
    Color([u8; 3]),
}

impl Shape {
    /// Has a rasterizer take the outline of the shape, which `map` takes from the drawing to pixels.
    pub fn outline(&self, map: &Affine, rasterizer: &mut Rasterizer) {
        let map = map.after(&self.map);
        rasterizer.go_by(map);
        match self.stroke {
            None => (self.steps.iter()).for_each(|step| rasterizer.take(*step)),
            Some(line) => {
                let tolerance = TOLERANCE / map.growth().max(f32::EPSILON);
                stroke(&self.steps, line, tolerance, &mut |step| {
                    rasterizer.take(step)
                });
            }
        }
        rasterizer.end(self.even_odd, self.opacity);
    }
}

impl Drawing {
    /// Reads an SVG; `None` for a text that is none, or that does not say how large it is.
    pub fn read(svg: &str) -> Option<Self> {
        let mut drawing = Self::default();
        let mut groups = Vec::new();
        let mut look = Look::default();
        let mut unseen = 0;
        let mut found = false;
        for tag in Tags(svg) {
            let is_defined = matches!(
                tag.name,
                "defs" | "clipPath" | "mask" | "pattern" | "symbol" | "marker" | "style"
            );
            if unseen > 0 || is_defined {
                match tag.kind {
                    Kind::Open => unseen += 1,
                    Kind::Close => unseen -= 1,
                    Kind::Empty => {}
                }
                continue;
            }
            if tag.kind == Kind::Close {
                look = groups.pop().unwrap_or_default();
                continue;
            }
            let own = look.with(&tag);
            if tag.name == "svg" && !found {
                (drawing.origin, drawing.size) = size_of(&tag)?;
                found = true;
            }
            let mut steps = Vec::new();
            read_shape(&tag, &mut steps);
            if found && !steps.is_empty() && !own.hidden {
                own.paint(steps, &mut drawing.shapes);
            }
            if tag.kind == Kind::Open {
                groups.push(std::mem::replace(&mut look, own));
            }
        }
        found.then_some(drawing)
    }

    /// Has a rasterizer take every shape as if all were in one ink, `map` taking the box to pixels.
    pub fn outline(&self, map: Affine, rasterizer: &mut Rasterizer) {
        rasterizer.begin(map);
        for shape in &self.shapes {
            shape.outline(&map, rasterizer);
        }
    }

    /// Takes the box to one so wide and so tall, as large as it fits in and in the middle.
    pub fn fitted(&self, [width, height]: Point) -> Affine {
        let by = (width / self.size[0]).min(height / self.size[1]);
        let left = (width - by * self.size[0]) / 2.0 - by * self.origin[0];
        let top = (height - by * self.size[1]) / 2.0 - by * self.origin[1];
        Affine([by, 0.0, 0.0, by, left, top])
    }
}

/// How shapes are painted, as the groups around them say and their own tag.
#[derive(Clone, Copy, Debug)]
struct Look {
    fill: Option<Paint>,
    line: Option<Paint>,
    stroke: Stroke,
    even_odd: bool,
    opacity: f32,
    fill_opacity: f32,
    line_opacity: f32,
    hidden: bool,
    map: Affine,
}

impl Default for Look {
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

impl Look {
    /// The look of what is in a tag, or of the tag itself.
    fn with(&self, tag: &Tag) -> Self {
        let mut look = *self;
        for (name, value) in tag.attributes() {
            if name != "style" {
                look.set(name, value);
                continue;
            }
            for part in value.split(';') {
                if let Some((name, value)) = part.split_once(':') {
                    look.set(name.trim(), value.trim());
                }
            }
        }
        look
    }

    fn set(&mut self, name: &str, value: &str) {
        let share = || {
            let share = first(value).unwrap_or(1.0);
            if value.ends_with('%') {
                share / 100.0
            } else {
                share
            }
        };
        match name {
            "fill" => paint_of(value, &mut self.fill),
            "stroke" => paint_of(value, &mut self.line),
            "stroke-width" => self.stroke.width = first(value).unwrap_or(self.stroke.width),
            "stroke-miterlimit" => self.stroke.miter = first(value).unwrap_or(self.stroke.miter),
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
            "fill-rule" => self.even_odd = value == "evenodd",
            "opacity" => self.opacity *= share(),
            "fill-opacity" => self.fill_opacity = share(),
            "stroke-opacity" => self.line_opacity = share(),
            "display" => self.hidden |= value == "none",
            "visibility" => self.hidden = value != "visible",
            "transform" => self.map = self.map.after(&map_of(value)),
            _ => {}
        }
    }

    /// Adds a path as it looks: filled, and under the line along it.
    fn paint(&self, steps: Vec<Step>, shapes: &mut Vec<Shape>) {
        let mut add = |steps, paint, opacity: f32, stroke| {
            let opacity = opacity * self.opacity;
            if opacity > 0.0 {
                shapes.push(Shape {
                    steps,
                    map: self.map,
                    stroke,
                    even_odd: self.even_odd && stroke.is_none(),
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
                add(steps, line, self.line_opacity, Some(self.stroke));
            }
            (None, None) => {}
        }
    }
}

/// The colors that have a name and are met in icons.
const NAMED: [(&str, [u8; 3]); 18] = [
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

/// Changes a paint to what is written; one we do not know is left as it is.
fn paint_of(value: &str, paint: &mut Option<Paint>) {
    *paint = match value {
        "none" | "transparent" => None,
        "currentColor" | "currentcolor" => Some(Paint::Ink),
        _ => color_of(value).map(Paint::Color).or(*paint),
    };
}

fn color_of(value: &str) -> Option<[u8; 3]> {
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
    let named = NAMED
        .iter()
        .find(|(name, _)| value.eq_ignore_ascii_case(name));
    named.map(|(_, color)| *color)
}

/// What a `transform` does, the last of its steps first.
fn map_of(value: &str) -> Affine {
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

/// Where the box of an `svg` starts and how large it is.
fn size_of(svg: &Tag) -> Option<(Point, Point)> {
    let given = |name| {
        svg.get(name)
            .filter(|value| !value.ends_with('%'))
            .and_then(first)
    };
    let (origin, size) = match svg
        .get("viewBox")
        .and_then(|value| Reader::new(value).numbers())
    {
        Some([x, y, width, height]) => ([x, y], [width, height]),
        None => ([0.0; 2], [given("width")?, given("height")?]),
    };
    let is_side = |side: &f32| side.is_finite() && *side > 0.0;
    size.iter().all(is_side).then_some((origin, size))
}

/// Adds the outline of a tag that is a shape.
fn read_shape(tag: &Tag, out: &mut Vec<Step>) {
    let side = |name| tag.get(name).and_then(first).unwrap_or(0.0);
    match tag.name {
        "path" => read_path(tag.get("d").unwrap_or_default(), out),
        "circle" | "ellipse" => {
            let radii = match tag.name {
                "circle" => [side("r"); 2],
                _ => [side("rx"), side("ry")],
            };
            if radii[0] > 0.0 && radii[1] > 0.0 {
                ellipse([side("cx"), side("cy")], radii, out);
            }
        }
        "rect" => {
            let size = [side("width"), side("height")];
            let round = ["rx", "ry"].map(|name| tag.get(name).and_then(first));
            let round = [round[0].or(round[1]), round[1].or(round[0])];
            if size[0] > 0.0 && size[1] > 0.0 {
                let round = round.map(|radius| radius.unwrap_or(0.0));
                rectangle([side("x"), side("y")], size, round, out);
            }
        }
        "line" => out.extend([
            Step::Move([side("x1"), side("y1")]),
            Step::Line([side("x2"), side("y2")]),
        ]),
        "polyline" | "polygon" => {
            let mut points = Reader::new(tag.get("points").unwrap_or_default());
            while let Some(point) = points.numbers() {
                out.push(if out.is_empty() {
                    Step::Move(point)
                } else {
                    Step::Line(point)
                });
            }
            if tag.name == "polygon" && !out.is_empty() {
                out.push(Step::Close);
            }
        }
        _ => {}
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Open,
    Close,
    Empty,
}

/// A tag, and what is written in it after its name.
#[derive(Clone, Copy, Debug)]
struct Tag<'a> {
    name: &'a str,
    kind: Kind,
    inside: &'a str,
}

impl<'a> Tag<'a> {
    fn attributes(&self) -> impl Iterator<Item = (&'a str, &'a str)> {
        let mut rest = self.inside;
        std::iter::from_fn(move || {
            let (name, after) = rest.split_once('=')?;
            let after = after.trim_start();
            let quote = after
                .chars()
                .next()
                .filter(|quote| matches!(quote, '"' | '\''))?;
            let (value, after) = after[1..].split_once(quote)?;
            rest = after;
            Some((name.trim(), value.trim()))
        })
    }

    fn get(&self, name: &str) -> Option<&'a str> {
        let mut attributes = self.attributes();
        attributes.find_map(|(known, value)| (known == name).then_some(value))
    }
}

/// The tags of a text, one after the other; what is between them is no part of a drawing.
struct Tags<'a>(&'a str);

impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;

    fn next(&mut self) -> Option<Tag<'a>> {
        loop {
            let (_, tag) = self.0.split_once('<')?;
            for (start, end) in [("!--", "-->"), ("![CDATA[", "]]>")] {
                if tag.starts_with(start) {
                    self.0 = tag.split_once(end)?.1;
                }
            }
            if tag.starts_with("!--") || tag.starts_with("![CDATA[") {
                continue;
            }
            let mut quote = None;
            let end = tag.find(|letter| match (quote, letter) {
                (None, '"' | '\'') => {
                    quote = Some(letter);
                    false
                }
                (Some(open), _) => {
                    if open == letter {
                        quote = None;
                    }
                    false
                }
                (None, _) => letter == '>',
            })?;
            self.0 = &tag[end + 1..];
            let tag = &tag[..end];
            if tag.starts_with(['?', '!']) {
                continue;
            }
            let (kind, tag) = match (tag.strip_prefix('/'), tag.strip_suffix('/')) {
                (Some(tag), _) => (Kind::Close, tag),
                (None, Some(tag)) => (Kind::Empty, tag),
                (None, None) => (Kind::Open, tag),
            };
            let end = tag.find(char::is_whitespace).unwrap_or(tag.len());
            let (name, inside) = tag.split_at(end);
            let name = name.rsplit(':').next().unwrap_or(name);
            return Some(Tag { name, kind, inside });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHECK: &str = r#"<?xml version="1.0"?>
        <!-- a > in a comment, and a <path d="M0 0"/> -->
        <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"
            fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"
            stroke-linejoin="round"><title>a > b</title>
            <path d="M20 6 9 17l-5-5"/>
        </svg>"#;

    fn read(inside: &str) -> Vec<Shape> {
        let svg = format!("<svg viewBox='0 0 10 10'>{inside}</svg>");
        Drawing::read(&svg).expect("a drawing").shapes
    }

    fn mask(drawing: &Drawing, side: f32) -> (Point, Vec<u8>) {
        let mut rasterizer = Rasterizer::default();
        drawing.outline(drawing.fitted([side; 2]), &mut rasterizer);
        let mask = rasterizer.mask(1024).expect("something");
        (
            [mask.width as f32, mask.height as f32],
            mask.texels.to_vec(),
        )
    }

    #[test]
    fn an_icon_of_lines_is_read_with_what_its_root_says() {
        let check = Drawing::read(CHECK).expect("a drawing");
        assert_eq!((check.origin, check.size), ([0.0; 2], [24.0; 2]));
        let [shape] = &check.shapes[..] else {
            panic!("one shape: {check:?}")
        };
        assert_eq!(shape.paint, Paint::Ink);
        assert_eq!(shape.steps.len(), 3);
        let line = shape.stroke.expect("a line");
        assert_eq!(
            (line.width, line.cap, line.join),
            (2.0, Cap::Round, Join::Round)
        );

        let ([width, height], texels) = mask(&check, 48.0);
        assert!((width - 36.0).abs() <= 1.0 && (height - 26.0).abs() <= 1.0);
        assert!(texels.contains(&255));
    }

    #[test]
    fn shapes_other_than_paths_have_their_area() {
        let around = std::f32::consts::PI;
        for (shape, area) in [
            ("<rect x='1' y='1' width='6' height='4'/>", 24.0),
            ("<rect width='6' height='4' rx='1'/>", 24.0 - 4.0 + around),
            ("<rect width='4' height='4' ry='9'/>", 4.0 * around),
            ("<circle cx='5' cy='5' r='2'/>", 4.0 * around),
            ("<ellipse cx='5' cy='5' rx='4' ry='2'/>", 8.0 * around),
            ("<polygon points='0,0 8,0 8 4'/>", 16.0),
            ("<polyline points='0,0 8,0 8 4'/>", 16.0),
            ("<line x1='1' y1='1' x2='9' y2='1' stroke='red'/>", 8.0),
        ] {
            let drawing = Drawing {
                size: [10.0; 2],
                shapes: read(shape),
                ..Drawing::default()
            };
            let (_, texels) = mask(&drawing, 80.0);
            let covered: f32 = texels.iter().map(|texel| f32::from(*texel)).sum();
            let covered = covered / 255.0 / 64.0;
            assert!(
                (covered - area).abs() < 0.02 * area,
                "{shape}: {covered}, not {area}"
            );
        }
    }

    #[test]
    fn a_group_says_how_what_is_in_it_looks() {
        let shapes = read(
            "<g fill='#f00' transform='translate(2 1)'>
               <g opacity='.5' style='fill-rule: evenodd; stroke:rgb(0, 128 255)'>
                 <path d='M0 0h1v1z' transform='scale(2)' fill-opacity='50%'/>
               </g>
               <path d='M0 0h1v1z'/>
             </g>
             <path d='M0 0h1v1z' fill='currentColor'/>",
        );
        let looks: Vec<_> = shapes
            .iter()
            .map(|shape| (shape.paint, shape.opacity, shape.stroke.is_some()))
            .collect();
        assert_eq!(
            looks,
            [
                (Paint::Color([255, 0, 0]), 0.25, false),
                (Paint::Color([0, 128, 255]), 0.5, true),
                (Paint::Color([255, 0, 0]), 1.0, false),
                (Paint::Ink, 1.0, false),
            ]
        );
        assert!(shapes[0].even_odd && !shapes[1].even_odd && !shapes[2].even_odd);
        assert_eq!(shapes[0].map.apply([1.0, 1.0]), [4.0, 3.0]);
        assert_eq!(shapes[2].map.apply([1.0, 1.0]), [3.0, 2.0]);
        assert_eq!(shapes[3].map, Affine::default());
    }

    #[test]
    fn what_is_only_defined_or_hidden_is_not_drawn() {
        let shapes = read(
            "<defs><g><path d='M0 0h9v9z'/></g><circle r='3'/></defs>
             <clipPath id='a'><rect width='3' height='3'/></clipPath>
             <style>.a > .b { fill: red }</style>
             <g display='none'><rect width='3' height='3'/></g>
             <rect width='3' height='3' fill='none'/>
             <text x='1'>words</text><rect width='1' height='1'/>",
        );
        assert_eq!(shapes.len(), 1);
    }

    #[test]
    fn a_transform_goes_from_its_last_step_to_its_first() {
        let there = |map: &str, at| map_of(map).apply(at).map(|side| (side * 1e3).round() / 1e3);
        assert_eq!(there("translate(10) scale(2)", [1.0, 1.0]), [12.0, 2.0]);
        assert_eq!(there("rotate(90)", [1.0, 0.0]), [0.0, 1.0]);
        assert_eq!(there("rotate(180, 5 5)", [1.0, 0.0]), [9.0, 10.0]);
        assert_eq!(
            there("matrix(1 0 0 1 3 4),skewX(45)", [0.0, 1.0]),
            [4.0, 5.0]
        );
        assert_eq!(there("nonsense(1)", [1.0, 2.0]), [1.0, 2.0]);
    }

    #[test]
    fn a_box_is_told_by_its_view_or_by_its_sides() {
        let size = |tag: &str| Drawing::read(tag).map(|drawing| (drawing.origin, drawing.size));
        let view = "<svg viewBox='-2 -4,20 10' width='100%'/>";
        assert_eq!(size(view), Some(([-2.0, -4.0], [20.0, 10.0])));
        assert_eq!(
            size("<svg width='16px' height='8'></svg>"),
            Some(([0.0; 2], [16.0, 8.0]))
        );
        for none in [
            "",
            "words",
            "<svg/>",
            "<svg width='100%' height='9'/>",
            "<svg viewBox='0 0 0 1'/>",
        ] {
            assert_eq!(size(none), None, "{none:?}");
        }
        let wide = Drawing::read(view).expect("a drawing");
        let map = wide.fitted([40.0, 40.0]);
        assert_eq!(map.apply([-2.0, -4.0]), [0.0, 10.0]);
        assert_eq!(map.apply([18.0, 6.0]), [40.0, 30.0]);
    }

    #[test]
    fn what_is_broken_is_read_as_far_as_it_goes() {
        for svg in [
            "<svg viewBox='0 0 9 9'><path d='M0 0h1",
            "<svg viewBox='0 0 9 9'></g></g><path",
            "<svg viewBox='0 0 9 9'><!-- ",
            "<svg viewBox='0 0 9 9'><path d=M0 fill/><rect width>",
            "<svg viewBox='0 0 9 9'><path d='M\u{e9}0'/><\u{e9}>",
        ] {
            let read = Drawing::read(svg).expect("its box");
            assert!(read.shapes.is_empty(), "{svg}: {read:?}");
        }
    }
}

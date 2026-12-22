//! The part of SVG that icons and drawings are made of: shapes, filled and stroked, in groups.

mod defined;
mod tags;

use defined::Defined;
use tags::{Kind, Tag, Tags};

use crate::numbers::{Reader, first};
use crate::path::{ellipse, rectangle};
use crate::raster::TOLERANCE;
use crate::{Affine, Cap, Join, Point, Rasterizer, Shader, Step, Stroke, read_path, stroke};

/// Shapes one over the other, in a box from `origin`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub origin: Point,
    pub size: Point,
    pub shapes: Vec<Shape>,
    pub gradients: Vec<Gradient>,
}

/// Colors for the points of a shape once `map` undoes itself; `of_box` counts in the shape's sides.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub shader: Shader,
    pub map: Affine,
    pub of_box: bool,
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

/// What a shape is in: the color of the text around it, one of its own, or a gradient by number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Ink,
    Color([u8; 3]),
    Gradient(u16),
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

/// How deep groups may be in one another.
const DEEPEST: u32 = 48;
/// How many tags are drawn, each time a `use` draws one counting anew.
const MOST_TAGS: u32 = 20_000;

/// A drawing on its way out of an SVG.
struct Reading<'a> {
    drawing: Drawing,
    defined: Defined<'a>,
    left: u32,
}

impl<'a> Reading<'a> {
    /// Adds what a tag draws and what is in it, up to where it closes.
    fn add(&mut self, tag: Tag<'a>, rest: &mut Tags<'a>, around: &Look, deep: u32) {
        if self.left == 0 {
            return;
        }
        self.left -= 1;
        let look = around.with(&tag, &self.defined);
        if tag.name == "use" {
            self.add_again(&tag, look, deep);
        }
        let mut steps = Vec::new();
        read_shape(&tag, &mut steps);
        if !steps.is_empty() && !look.hidden {
            look.paint(steps, &mut self.drawing.shapes);
        }
        if tag.kind != Kind::Open {
            return;
        }
        while let Some(inside) = rest.next() {
            match inside.kind {
                Kind::Close => return,
                _ if deep == DEEPEST || is_only_named(inside.name) => inside.skip(rest),
                _ => self.add(inside, rest, &look, deep + 1),
            }
        }
    }

    /// Adds what a `use` names, where and as it says.
    fn add_again(&mut self, tag: &Tag<'a>, mut look: Look, deep: u32) {
        let name = tag.get("href").and_then(|name| name.strip_prefix('#'));
        let named = name.and_then(|name| self.defined.tag(name));
        let Some((named, mut rest)) = named.filter(|_| deep < DEEPEST) else {
            return;
        };
        let side = |name| tag.get(name).and_then(first);
        let place = ["x", "y"].map(|name| side(name).unwrap_or(0.0));
        look.map = look.map.after(&Affine::translate(place));
        if let Some((origin, size)) = named.get("viewBox").and_then(|_| size_of(&named)) {
            let [across, down] = self.drawing.size;
            let room = [
                side("width").unwrap_or(across),
                side("height").unwrap_or(down),
            ];
            look.map = look.map.after(&fit(origin, size, room));
        }
        self.add(named, &mut rest, &look, deep + 1);
    }
}

/// Whether what is in a tag shows only where something else names it.
fn is_only_named(tag: &str) -> bool {
    matches!(
        tag,
        "defs"
            | "clipPath"
            | "mask"
            | "pattern"
            | "symbol"
            | "marker"
            | "style"
            | "linearGradient"
            | "radialGradient"
    )
}

/// Takes a box to one so wide and so tall, as large as it fits in and in the middle.
fn fit(origin: Point, size: Point, [width, height]: Point) -> Affine {
    let by = (width / size[0]).min(height / size[1]);
    let left = (width - by * size[0]) / 2.0 - by * origin[0];
    let top = (height - by * size[1]) / 2.0 - by * origin[1];
    Affine([by, 0.0, 0.0, by, left, top])
}

impl Drawing {
    /// Reads an SVG; `None` for a text that is none, or that does not say how large it is.
    pub fn read(svg: &str) -> Option<Self> {
        let mut tags = Tags(svg);
        let root = tags.find(|tag| tag.name == "svg" && tag.kind != Kind::Close)?;
        let (origin, size) = size_of(&root)?;
        let defined = Defined::read(svg);
        let mut reading = Reading {
            drawing: Self {
                origin,
                size,
                shapes: Vec::new(),
                gradients: defined.gradients(size),
            },
            defined,
            left: MOST_TAGS,
        };
        reading.add(root, &mut tags, &Look::default(), 0);
        Some(reading.drawing)
    }

    /// Has a rasterizer take every shape as if all were in one ink, `map` taking the box to pixels.
    pub fn outline(&self, map: Affine, rasterizer: &mut Rasterizer) {
        rasterizer.begin(map);
        for shape in &self.shapes {
            shape.outline(&map, rasterizer);
        }
    }

    /// Takes the box to one so wide and so tall, as large as it fits in and in the middle.
    pub fn fitted(&self, room: Point) -> Affine {
        fit(self.origin, self.size, room)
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
    fn with<'a>(&self, tag: &Tag<'a>, defined: &Defined<'a>) -> Self {
        let mut look = *self;
        for (name, value) in tag.attributes().chain(defined.styles(tag)) {
            look.set(name, value, defined);
        }
        look
    }

    fn set(&mut self, name: &str, value: &str, defined: &Defined) {
        let share = || share_of(value).unwrap_or(1.0);
        match name {
            "fill" => defined.paint(value, &mut self.fill),
            "stroke" => defined.paint(value, &mut self.line),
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

/// A number, or a hundredth of one with a sign for that.
fn share_of(value: &str) -> Option<f32> {
    let share = first(value)?;
    Some(match value.ends_with('%') {
        true => share / 100.0,
        false => share,
    })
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
    fn a_class_says_how_a_shape_looks_and_its_style_more() {
        let shapes = read(
            "<style type='text/css'>.a, g.b{fill:#00f;} .c{stroke:lime;stroke-width:3px}</style>
             <path class='a c' fill='red' d='M0 0h1v1z'/>
             <path class='a' style='fill:none' d='M0 0h1v1z'/>
             <path class='b' d='M0 0h1v1z'/>",
        );
        let paints: Vec<_> = shapes.iter().map(|shape| shape.paint).collect();
        let [blue, lime] = [[0, 0, 255], [0, 255, 0]].map(Paint::Color);
        assert_eq!(paints, [blue, lime, blue]);
        assert_eq!(shapes[1].stroke.map(|line| line.width), Some(3.0));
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
    fn a_shape_is_drawn_wherever_it_is_named() {
        let shapes = read(
            "<defs><g id='two' fill='red'><path d='M0 0h1v1z'/><path id='one' d='M0 0h2v2z'/></g>
             <symbol id='sign' viewBox='0 0 2 2'><path d='M0 0h2v2z'/></symbol></defs>
             <use href='#two' x='3' y='1' opacity='.5'/>
             <use xlink:href='#one' transform='scale(2)' fill='blue'></use>
             <use href='#sign' x='4' width='6' height='6'/>
             <use href='#none'/><use/>",
        );
        let looks: Vec<_> = shapes
            .iter()
            .map(|shape| (shape.paint, shape.opacity, shape.map.apply([1.0, 1.0])))
            .collect();
        let [red, blue, black] = [[255, 0, 0], [0, 0, 255], [0; 3]].map(Paint::Color);
        assert_eq!(
            looks,
            [
                (red, 0.5, [4.0, 2.0]),
                (red, 0.5, [4.0, 2.0]),
                (blue, 1.0, [2.0, 2.0]),
                (black, 1.0, [7.0, 3.0]),
            ]
        );
    }

    #[test]
    fn what_names_itself_or_has_no_end_of_groups_is_left_at_some_point() {
        let itself = "<g id='a'><use href='#a'/><use href='#a'/><path d='M0 0h1v1z'/></g>";
        assert!(!read(itself).is_empty());
        let deep = format!("{}<path d='M0 0h1v1z'/>", "<g>".repeat(100_000));
        assert!(read(&deep).is_empty());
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

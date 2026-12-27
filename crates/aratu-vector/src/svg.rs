//! Parses the subset of SVG used by icons and illustrations: shapes, strokes, groups and gradients.

mod colors;
mod defined;
mod filters;
mod rules;
mod shapes;
mod stencils;
mod style;
mod tags;
mod values;

use defined::Definitions;
use shapes::read_shape;
use style::{Effects, PaintStyle};
use tags::{Kind, Tag, Tags};
use values::parse_length;

use crate::bounds::Bounds;
use crate::numbers::{Reader, leading_number};
use crate::path::push_rect;
use crate::{Affine, Drawing, Group, Item, Paint, Point, Shape, StencilKind};

const MAX_DEPTH: u32 = 48;
const MAX_TAGS: u32 = 20_000;
// A `use` repeats a path, so a small file can hold a drawing of any size.
const MAX_STEPS: usize = 1 << 20;

struct SvgReader<'a> {
    defined: Definitions<'a>,
    view: Bounds,
    tags_left: u32,
    steps_left: usize,
}

impl<'a> SvgReader<'a> {
    fn read_element(
        &mut self,
        tag: Tag<'a>,
        rest: &mut Tags<'a>,
        around: &PaintStyle,
        deep: u32,
        out: &mut Vec<Item>,
    ) {
        if self.tags_left == 0 || self.steps_left == 0 {
            return;
        }
        self.tags_left -= 1;
        let (mut style, mut effects) = around.inherit(&tag, &self.defined);
        if tag.name == "svg" && deep > 0 {
            let [across, down] = around.viewport;
            let side = |name, whole, unless: f32| {
                let given = tag.get(name).and_then(|value| parse_length(value, whole));
                given.unwrap_or(unless * whole)
            };
            let corner = [side("x", across, 0.0), side("y", down, 0.0)];
            let size = [side("width", across, 1.0), side("height", down, 1.0)];
            effects.window = Some(style.enter(&tag, corner, size));
        }
        let first = out.len();
        if tag.name == "use" {
            self.read_use(&tag, &style, deep, out);
        }
        self.read_shape(&tag, &style, out);
        if tag.kind == Kind::Open {
            self.read_children(rest, &style, deep, out);
        }
        self.finish_group(effects, &style, first, deep, out);
    }

    fn finish_group(
        &mut self,
        effects: Effects,
        style: &PaintStyle,
        first: usize,
        deep: u32,
        out: &mut Vec<Item>,
    ) {
        if effects.is_none() {
            return;
        }
        let mut group = Group {
            opacity: effects.opacity,
            ..Group::new(out.split_off(first))
        };
        if let Some(window) = effects.window.filter(|_| !effects.overflows) {
            self.cut(&mut group, vec![Item::Shape(window)], StencilKind::Alpha);
        }
        let mut outside = style.clone();
        outside.map = effects.map;
        if let Some(filter) = effects.filter {
            self.filter(&mut group, filter, &outside, deep);
        }
        if let Some(name) = effects.clip {
            self.clip(&mut group, name, &outside, deep);
        }
        if let Some(name) = effects.mask {
            self.mask(&mut group, name, &outside, deep);
        }
        push_group(group, out);
    }

    fn view_size(&self) -> Point {
        let [low, high] = self.view;
        [high[0] - low[0], high[1] - low[1]]
    }

    fn read_children(
        &mut self,
        rest: &mut Tags<'a>,
        style: &PaintStyle,
        deep: u32,
        out: &mut Vec<Item>,
    ) {
        while let Some(inside) = rest.next() {
            match inside.kind {
                Kind::Close => return,
                _ if deep == MAX_DEPTH || is_definition(inside.name) => inside.skip_children(rest),
                _ => self.read_element(inside, rest, style, deep + 1, out),
            }
        }
    }

    fn read_shape(&mut self, tag: &Tag<'a>, style: &PaintStyle, out: &mut Vec<Item>) {
        let mut steps = Vec::new();
        read_shape(tag, style.viewport, &mut steps);
        if steps.is_empty() || style.hidden {
            return;
        }
        let path_length = tag.get("pathLength").and_then(leading_number);
        let stroke = style.stroke_of(&steps, path_length);
        let dashes = stroke.as_ref().map_or(0, |line| line.dash_count(&steps));
        self.steps_left = self.steps_left.saturating_sub(steps.len() + dashes);
        style.push_shapes(steps, stroke, out);
    }

    fn read_use(&mut self, tag: &Tag<'a>, around: &PaintStyle, deep: u32, out: &mut Vec<Item>) {
        let name = tag.get("href").and_then(|name| name.strip_prefix('#'));
        let named = name.and_then(|name| self.defined.named(name));
        let Some(mut named) = named.filter(|_| deep < MAX_DEPTH) else {
            return;
        };
        let [across, down] = around.viewport;
        let side = |name, whole| tag.get(name).and_then(|value| parse_length(value, whole));
        let mut style = around.clone();
        let corner = [side("x", across), side("y", down)].map(Option::unwrap_or_default);
        style.map = style.map.after(&Affine::translate(corner));
        if named.tag.name != "symbol" {
            return self.read_element(named.tag, &mut named.rest, &style, deep + 1, out);
        }
        let size = [
            side("width", across).unwrap_or(across),
            side("height", down).unwrap_or(down),
        ];
        let (mut inside, mut effects) = style.inherit(&named.tag, &self.defined);
        effects.window = Some(inside.enter(&named.tag, [0.0; 2], size));
        let first = out.len();
        if named.tag.kind == Kind::Open {
            self.read_children(&mut named.rest, &inside, deep + 1, out);
        }
        self.finish_group(effects, &inside, first, deep + 1, out);
    }
}

fn push_group(mut group: Group, out: &mut Vec<Item>) {
    if group.opacity <= 0.0 || group.items.is_empty() {
        return;
    }
    if group.area.is_none() && group.stencils.is_empty() {
        let own = match &mut group.items[..] {
            [Item::Shape(shape)] => Some(&mut shape.opacity),
            [Item::Group(inner)] => Some(&mut inner.opacity),
            _ => None,
        };
        if let Some(own) = own {
            *own *= group.opacity;
            group.opacity = 1.0;
        }
        if group.opacity >= 1.0 {
            out.append(&mut group.items);
            return;
        }
    }
    out.push(Item::Group(group));
}

fn is_definition(tag: &str) -> bool {
    matches!(
        tag,
        "defs"
            | "clipPath"
            | "mask"
            | "pattern"
            | "symbol"
            | "marker"
            | "filter"
            | "style"
            | "linearGradient"
            | "radialGradient"
    )
}

impl Drawing {
    /// Parses an SVG; `None` when it is not valid or has no size.
    pub fn parse(svg: &str) -> Option<Self> {
        let mut tags = Tags(svg);
        let root = tags.find(|tag| tag.name == "svg" && tag.kind != Kind::Close)?;
        let (origin, size) = view_box(&root).or_else(|| given_size(&root))?;
        let defined = Definitions::read(svg);
        let gradients = defined.gradients(size);
        let mut items = Vec::new();
        let mut reader = SvgReader {
            defined,
            view: [origin, [origin[0] + size[0], origin[1] + size[1]]],
            tags_left: MAX_TAGS,
            steps_left: MAX_STEPS,
        };
        let around = PaintStyle::new(Affine::default(), size);
        reader.read_element(root, &mut tags, &around, 0, &mut items);
        Some(Self {
            origin,
            size,
            items,
            gradients,
        })
    }
}

/// Returns the size that an SVG asks for: its `width` and `height`, or that of its view box. The first
/// tag of the file is enough.
pub fn size_of_svg(svg: &str) -> Option<Point> {
    let root = Tags(svg).find(|tag| tag.name == "svg" && tag.kind != Kind::Close)?;
    let sides = [given_side(&root, "width"), given_side(&root, "height")];
    let of_box = view_box(&root).map(|(_, size)| size);
    let size = match (sides, of_box) {
        ([Some(width), Some(height)], _) => [width, height],
        ([Some(width), None], Some(size)) => [width, width * size[1] / size[0]],
        ([None, Some(height)], Some(size)) => [height * size[0] / size[1], height],
        (_, of_box) => of_box?,
    };
    is_size(size).then_some(size)
}

fn view_box(tag: &Tag) -> Option<(Point, Point)> {
    let [x, y, width, height] = Reader::new(tag.get("viewBox")?).numbers()?;
    is_size([width, height]).then_some(([x, y], [width, height]))
}

fn given_side(svg: &Tag, name: &str) -> Option<f32> {
    let given = svg.get(name).filter(|value| !value.ends_with('%'));
    given.and_then(leading_number)
}

fn given_size(svg: &Tag) -> Option<(Point, Point)> {
    let size = [given_side(svg, "width")?, given_side(svg, "height")?];
    is_size(size).then_some(([0.0; 2], size))
}

fn is_size(size: Point) -> bool {
    size.iter().all(|side| side.is_finite() && *side > 0.0)
}

fn solid_box(corner: Point, size: Point, map: Affine) -> Shape {
    let mut steps = Vec::new();
    push_rect(corner, size, [0.0; 2], &mut steps);
    Shape {
        steps,
        map,
        stroke: None,
        even_odd: false,
        paint: Paint::Ink,
        opacity: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::fit_transform;
    use crate::{Cap, Join, Rasterizer};

    const CHECK: &str = r#"<?xml version="1.0"?>
        <!-- a > in a comment, and a <path d="M0 0"/> -->
        <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"
            fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"
            stroke-linejoin="round"><title>a > b</title>
            <path d="M20 6 9 17l-5-5"/>
        </svg>"#;

    fn read(inside: &str) -> Vec<Item> {
        let svg = format!("<svg viewBox='0 0 10 10'>{inside}</svg>");
        Drawing::parse(&svg).expect("a drawing").items
    }

    fn read_shapes(inside: &str) -> Vec<Shape> {
        let items = read(inside).into_iter();
        items
            .map(|item| match item {
                Item::Shape(shape) => shape,
                other => panic!("not only shapes: {other:?}"),
            })
            .collect()
    }

    fn mask(drawing: &Drawing, side: f32) -> (Point, Vec<u8>) {
        let mut rasterizer = Rasterizer::default();
        let mask = drawing.cover([0.0; 2], [side; 2], 1024, &mut rasterizer);
        let mask = mask.expect("something");
        (
            [mask.width as f32, mask.height as f32],
            mask.texels.to_vec(),
        )
    }

    #[test]
    fn an_svg_asks_for_a_size_or_has_that_of_its_view_box() {
        let size = |attributes: &str| size_of_svg(&format!("<!-- <svg> --><svg {attributes}>"));
        assert_eq!(size("width='24px' height='16'"), Some([24.0, 16.0]));
        let boxed = "viewBox='5 5 48 32'";
        assert_eq!(size(boxed), Some([48.0, 32.0]));
        assert_eq!(
            size(&format!("{boxed} width='24' height='24'")),
            Some([24.0; 2])
        );
        assert_eq!(size(&format!("{boxed} height='8'")), Some([12.0, 8.0]));
        assert_eq!(
            size(&format!("{boxed} width='12' height='100%'")),
            Some([12.0, 8.0])
        );
        assert_eq!(size("width='24'"), None);
        assert_eq!(size("width='0' height='9'"), None);
        assert_eq!(size_of_svg("<svg width='24' height='16"), None, "cut");
    }

    #[test]
    fn an_icon_of_lines_is_read_with_what_its_root_says() {
        let check = Drawing::parse(CHECK).expect("a drawing");
        assert_eq!((check.origin, check.size), ([0.0; 2], [24.0; 2]));
        let [Item::Shape(shape)] = &check.items[..] else {
            panic!("one shape: {check:?}")
        };
        assert_eq!(shape.paint, Paint::Ink);
        assert_eq!(shape.steps.len(), 3);
        let line = shape.stroke.as_ref().expect("a line");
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
                items: read(shape),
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
        let shapes = read_shapes(
            "<g fill='#f00' transform='translate(2 1)'>
               <g style='fill-rule: evenodd; stroke:rgb(0, 128 255)'>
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
                (Paint::Color([255, 0, 0]), 0.5, false),
                (Paint::Color([0, 128, 255]), 1.0, true),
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
    fn a_group_is_kept_only_if_shapes_over_each_other_fade() {
        let faded = read("<g opacity='.5'><path d='M0 0h1v1z' style='opacity:50%'/></g>");
        let [Item::Shape(shape)] = &faded[..] else {
            panic!("one shape: {faded:?}")
        };
        assert_eq!(shape.opacity, 0.25);

        let two = "<path d='M0 0h1v1z'/><path d='M0 0h2v2z'/>";
        assert_eq!(read(&format!("<g opacity='1'>{two}</g>")), read(two));
        assert_eq!(read(&format!("<g opacity='0'>{two}</g>")), []);
        let both = read(&format!("<g opacity='.5'><g opacity='.5'>{two}</g></g>"));
        let [Item::Group(group)] = &both[..] else {
            panic!("one group: {both:?}")
        };
        assert_eq!((group.items.len(), group.opacity), (2, 0.25));
    }

    #[test]
    fn a_class_says_how_a_shape_looks_and_its_style_more() {
        let shapes = read_shapes(
            "<style type='text/css'>.a, g.b{fill:#00f;} .c{stroke:lime;stroke-width:3px}</style>
             <path class='a c' fill='red' d='M0 0h1v1z'/>
             <path class='a' style='fill:none' d='M0 0h1v1z'/>
             <path class='b' d='M0 0h1v1z'/>",
        );
        let paints: Vec<_> = shapes.iter().map(|shape| shape.paint).collect();
        let [blue, lime] = [[0, 0, 255], [0, 255, 0]].map(Paint::Color);
        assert_eq!(paints, [blue, lime, blue]);
        let line = shapes[1].stroke.as_ref();
        assert_eq!(line.map(|line| line.width), Some(3.0));
    }

    #[test]
    fn what_is_only_defined_or_hidden_is_not_drawn() {
        let shapes = read_shapes(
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
        let shapes = read_shapes(
            "<defs><g id='two' fill='red'><path d='M0 0h1v1z'/><path id='one' d='M0 0h2v2z'/></g>
             <symbol id='sign' viewBox='0 0 2 2'><path d='M0 0h2v2z'/></symbol></defs>
             <use href='#two' x='3' y='1' fill-opacity='.5'/>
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
    fn a_drawing_in_a_drawing_has_a_view_of_its_own() {
        let inner = "x='2' y='1' width='50%' height='4' viewBox='0 0 2 2'";
        for (tags, shown) in [
            (format!("<svg {inner}><path d='M0 0h9v9z'/></svg>"), true),
            (
                format!("<svg {inner} overflow='visible'><path d='M0 0h9v9z'/></svg>"),
                false,
            ),
            (format!("<svg {inner}><path d='M0 0h1v1z'/></svg>"), false),
            (
                "<symbol id='a' viewBox='0 0 2 2'><path d='M0 0h9v9z'/></symbol>
                 <use href='#a' x='2' y='1' width='5' height='40%'/>"
                    .to_owned(),
                true,
            ),
        ] {
            let items = read(&tags);
            let (shapes, area) = match &items[..] {
                [Item::Group(group)] => (&group.items[..], group.area),
                shapes => (shapes, None),
            };
            let [Item::Shape(shape)] = shapes else {
                panic!("{tags}: {items:?}")
            };
            assert_eq!(shape.map.apply([1.0, 1.0]), [4.5, 3.0], "{tags}");
            assert_eq!(area, shown.then_some([[2.0, 1.0], [7.0, 5.0]]), "{tags}");
        }
    }

    #[test]
    fn a_length_may_be_a_part_of_the_view() {
        let svg = "<svg viewBox='0 0 30 40'><rect x='10%' width='100%' height='50%'/>
            <line x2='50%' y2='50%' stroke='red'/><circle cx='50%' cy='50%' r='10%'/>
            <svg width='50%' height='50%'><rect width='100%' height='100%'/></svg></svg>";
        let items = Drawing::parse(svg).expect("a drawing").items;
        let bounds = items.iter().map(|item| {
            let bounds = item.bounds(&Affine::default()).expect("a shape");
            bounds.map(|corner| corner.map(f32::round))
        });
        let wanted = [
            [[3.0, 0.0], [33.0, 20.0]],
            [[0.0, 0.0], [15.0, 20.0]],
            [[-2.0, -2.0], [17.0, 22.0]],
            [[11.0, 16.0], [19.0, 24.0]],
            [[0.0, 0.0], [15.0, 20.0]],
        ];
        assert_eq!(bounds.collect::<Vec<_>>(), wanted);
    }

    #[test]
    fn a_small_file_does_not_make_a_drawing_without_end() {
        let steps = "h1".repeat(2_000);
        let uses = "<use href='#a'/>".repeat(5_000);
        let shapes = read_shapes(&format!("<path id='a' d='M0 0{steps}'/>{uses}"));
        let steps: usize = shapes.iter().map(|shape| shape.steps.len()).sum();
        assert!((MAX_STEPS..MAX_STEPS + 4_000).contains(&steps), "{steps}");
    }

    #[test]
    fn what_names_itself_or_has_no_end_of_groups_is_left_at_some_point() {
        let itself = "<g id='a'><use href='#a'/><use href='#a'/><path d='M0 0h1v1z'/></g>";
        assert!(!read(itself).is_empty());
        let deep = format!("{}<path d='M0 0h1v1z'/>", "<g>".repeat(100_000));
        assert!(read(&deep).is_empty());
    }

    #[test]
    fn a_box_is_told_by_its_view_or_by_its_sides() {
        let size = |tag: &str| Drawing::parse(tag).map(|drawing| (drawing.origin, drawing.size));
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
        let wide = Drawing::parse(view).expect("a drawing");
        let map = fit_transform(wide.origin, wide.size, [40.0, 40.0]);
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
            let read = Drawing::parse(svg).expect("its box");
            assert!(read.items.is_empty(), "{svg}: {read:?}");
        }
    }
}

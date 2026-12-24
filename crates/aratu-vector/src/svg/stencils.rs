//! Reads what cuts a group.

use super::defined::Named;
use super::style::PaintStyle;
use super::tags::Tag;
use super::values::parse_length;
use super::{MAX_DEPTH, SvgReader};
use crate::bounds::{Bounds, around, contains, intersection, union};
use crate::path::{flatten_path, push_rect};
use crate::{Affine, Group, Item, Paint, Point, Shape, Stencil, StencilKind};

const PARTS_OF_A_CURVE: f32 = 16.0;
const OF_BOX: &str = "objectBoundingBox";

impl<'a> SvgReader<'a> {
    pub(super) fn clip(&mut self, group: &mut Group, name: &str, style: &PaintStyle, deep: u32) {
        let Some(mut clip) = self.definition(name, "clipPath", deep) else {
            return;
        };
        let is_of_box = clip.tag.get("clipPathUnits") == Some(OF_BOX);
        let Some(map) = units(is_of_box, &style.map, group) else {
            return group.items.clear();
        };
        let mut items = Vec::new();
        let inside = PaintStyle::of_clip(map);
        self.read_element(clip.tag, &mut clip.rest, &inside, deep + 1, &mut items);
        self.cut(group, items, StencilKind::Alpha);
    }

    pub(super) fn mask(&mut self, group: &mut Group, name: &str, style: &PaintStyle, deep: u32) {
        let Some(mut mask) = self.definition(name, "mask", deep) else {
            return;
        };
        let is_of_box = mask.tag.get("maskContentUnits") == Some(OF_BOX);
        let region = self.mask_region(&mask.tag, &style.map, group);
        let (Some(map), Some(region)) = (units(is_of_box, &style.map, group), region) else {
            return group.items.clear();
        };
        self.cut(group, vec![Item::Shape(region)], StencilKind::Alpha);

        let inside = self.style_where_defined(&mask, map);
        let (_, effects) = inside.inherit(&mask.tag, &self.defined);
        let kind = if effects.is_alpha_mask {
            StencilKind::Alpha
        } else {
            StencilKind::Luminance
        };
        let mut items = Vec::new();
        self.read_element(mask.tag, &mut mask.rest, &inside, deep + 1, &mut items);
        self.cut(group, items, kind);
    }

    fn definition(&self, name: &str, tag: &str, deep: u32) -> Option<Named<'a>> {
        let named = self.defined.named(name)?;
        (named.tag.name == tag && deep < MAX_DEPTH).then_some(named)
    }

    fn style_where_defined(&self, named: &Named<'a>, map: Affine) -> PaintStyle {
        let mut style = PaintStyle::default();
        for tag in self.defined.tags_around(named) {
            (style, _) = style.inherit(&tag, &self.defined);
        }
        style.hidden = false;
        style.map = map;
        style
    }

    fn mask_region(&self, mask: &Tag, map: &Affine, group: &Group) -> Option<Shape> {
        let is_of_box = mask.get("maskUnits") != Some("userSpaceOnUse");
        let [width, height] = if is_of_box {
            [1.0; 2]
        } else {
            self.view_size()
        };
        let side = |name, whole: f32, unless: f32| {
            let given = mask.get(name).and_then(|value| parse_length(value, whole));
            given.unwrap_or(unless * whole)
        };
        let corner = [side("x", width, -0.1), side("y", height, -0.1)];
        let size = [side("width", width, 1.2), side("height", height, 1.2)];
        let mut steps = Vec::new();
        push_rect(corner, size, [0.0; 2], &mut steps);
        Some(Shape {
            steps,
            map: units(is_of_box, map, group)?,
            stroke: None,
            even_odd: false,
            paint: Paint::Ink,
            opacity: 1.0,
        })
    }

    fn cut(&self, group: &mut Group, items: Vec<Item>, kind: StencilKind) {
        let shown = group.bounds(&Affine::default());
        let shown = shown.and_then(|bounds| intersection(bounds, self.view));
        let Some(shown) = shown.filter(|_| !items.is_empty()) else {
            return group.items.clear();
        };
        let is_solid =
            |shape: &Shape| kind == StencilKind::Alpha || shape.paint == Paint::Color([255; 3]);
        let area = match &items[..] {
            [Item::Shape(shape)] if is_solid(shape) => shape.as_box(),
            _ => None,
        };
        let Some(area) = area else {
            group.stencils.push(Stencil { items, kind });
            return;
        };
        let [width, height] = self.view_size();
        if contains(area, shown, 1e-3 * width.max(height)) {
            return;
        }
        match group
            .area
            .map_or(Some(area), |before| intersection(before, area))
        {
            Some(area) => group.area = Some(area),
            None => group.items.clear(),
        }
    }
}

fn units(are_of_box: bool, map: &Affine, group: &Group) -> Option<Affine> {
    if !are_of_box {
        return Some(*map);
    }
    let [low, high] = geometry_bounds(&group.items, &map.inverse()?)?;
    let size = [high[0] - low[0], high[1] - low[1]];
    let has_area = size[0] > 0.0 && size[1] > 0.0;
    has_area.then(|| map.after(&Affine([size[0], 0.0, 0.0, size[1], low[0], low[1]])))
}

fn geometry_bounds(items: &[Item], back: &Affine) -> Option<Bounds> {
    let bounds = items.iter().filter_map(|item| match item {
        Item::Shape(shape) => shape_bounds(shape, back),
        Item::Group(group) => geometry_bounds(&group.items, back),
    });
    bounds.reduce(union)
}

fn shape_bounds(shape: &Shape, back: &Affine) -> Option<Bounds> {
    let map = back.after(&shape.map);
    let mut ends: Vec<Point> = Vec::new();
    flatten_path(&shape.steps, PARTS_OF_A_CURVE, |from, to| {
        ends.extend([from, to].map(|end| map.apply(end)));
    });
    around(ends)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Drawing, PathCommand};

    const SHAPES: &str = "<path d='M0 0h20v20H0z'/><path d='M0 0h20v9H0z'/>";

    fn read(inside: &str) -> Vec<Item> {
        let svg = format!("<svg viewBox='0 0 20 20'>{inside}</svg>");
        Drawing::parse(&svg).expect("a drawing").items
    }

    fn group(inside: &str) -> Group {
        match read(inside).pop() {
            Some(Item::Group(group)) => group,
            other => panic!("{inside}: not a group: {other:?}"),
        }
    }

    #[test]
    fn a_clip_of_one_box_is_an_area_and_any_other_a_stencil() {
        for (clip, area) in [
            (
                "<rect x='2' y='3' width='4' height='5'/>",
                Some([[2.0, 3.0], [6.0, 8.0]]),
            ),
            ("<path d='M6 3v5H2V3z'/>", Some([[2.0, 3.0], [6.0, 8.0]])),
            (
                "<path d='M0 0h4v4H0V0' transform='scale(2)'/>",
                Some([[0.0, 0.0], [8.0, 8.0]]),
            ),
            (
                "<rect width='4' height='4' transform='rotate(90)translate(3 -9)'/>",
                Some([[5.0, 3.0], [9.0, 7.0]]),
            ),
            ("<rect width='4' height='4' transform='rotate(45)'/>", None),
            ("<rect width='4' height='4' rx='1'/>", None),
            ("<path d='M0 0h4v4z'/>", None),
            ("<path d='M0 0h4v4L1 4z'/>", None),
            ("<path d='M0 0h4L2 4H0z'/>", None),
            ("<path d='M0 0L4 4H0L4 0z'/>", None),
            (
                "<rect width='4' height='4'/><rect width='2' height='6'/>",
                None,
            ),
        ] {
            let group = group(&format!(
                "<clipPath id='a'>{clip}</clipPath><g clip-path='url(#a)'>{SHAPES}</g>"
            ));
            assert_eq!(group.stencils.len(), usize::from(area.is_none()), "{clip}");
            let same = match (group.area, area) {
                (Some(found), Some(wanted)) => {
                    contains(found, wanted, 1e-3) && contains(wanted, found, 1e-3)
                }
                (found, wanted) => found == wanted,
            };
            assert!(same, "{clip}: {:?}", group.area);
        }
    }

    #[test]
    fn a_clip_that_cuts_nothing_is_left_out() {
        for clip in [
            "<clipPath id='a'><path fill='#fff' d='M0 0h20v20H0z'/></clipPath>",
            "<clipPath id='a'><rect width='50' height='20.01' x='-1' y='-.01'/></clipPath>",
            "<rect id='a' width='1' height='1'/>",
        ] {
            let items = read(&format!("{clip}<g clip-path='url(#a)'>{SHAPES}</g>"));
            let shapes = items.iter().filter(|item| matches!(item, Item::Shape(_)));
            assert!(shapes.count() >= 2, "{clip}: {items:?}");
        }
        let past = "<path d='M-9 -9h40v40h-40z'/>";
        let view = "<clipPath id='a'><rect width='20' height='20'/></clipPath>";
        let items = read(&format!("{view}<g clip-path='url(#a)'>{past}</g>"));
        assert_eq!(items, read(past), "what is past the view box never shows");
    }

    #[test]
    fn a_clip_of_nothing_shows_nothing() {
        for clip in [
            "<clipPath id='a'/>",
            "<clipPath id='a'><rect width='4' height='4' display='none'/></clipPath>",
        ] {
            let items = read(&format!("{clip}<g clip-path='url(#a)'>{SHAPES}</g>"));
            assert_eq!(items, [], "{clip}");
        }
    }

    #[test]
    fn a_clip_has_its_own_rule_and_no_paint() {
        let group = group(&format!(
            "<clipPath id='a' clip-rule='evenodd' opacity='.5'>
             <path fill='none' stroke='red' fill-rule='nonzero' d='M0 0h4v4z'/></clipPath>
             <g clip-path='url(#a)'>{SHAPES}</g>"
        ));
        let [Item::Shape(shape)] = &group.stencils[0].items[..] else {
            panic!("one shape: {group:?}")
        };
        assert!(shape.even_odd && shape.stroke.is_none());
        assert_eq!((shape.paint, shape.opacity), (Paint::Ink, 1.0));
    }

    #[test]
    fn a_clip_is_in_the_units_of_what_names_it() {
        let moved = group(&format!(
            "<clipPath id='a' transform='translate(1)'><rect width='4' height='4'/></clipPath>
             <g clip-path='url(#a)' transform='translate(10) scale(2)'>{SHAPES}</g>"
        ));
        assert_eq!(moved.area, Some([[12.0, 0.0], [20.0, 8.0]]));

        let of_box = "<clipPath id='a' clipPathUnits='objectBoundingBox'>
            <rect width='.5' height='1'/></clipPath>";
        let half = group(&format!(
            "{of_box}<ellipse cx='10' cy='10' rx='4' ry='2' stroke='red' clip-path='url(#a)'/>"
        ));
        let [low, high] = half.area.expect("a box");
        for (found, wanted) in [(low, [6.0, 8.0]), (high, [10.0, 12.0])] {
            let off = [0, 1].map(|side| (found[side] - wanted[side]).abs());
            assert!(off[0].max(off[1]) < 0.01, "{found:?}, not {wanted:?}");
        }
        let flat = read(&format!(
            "{of_box}<path d='M0 5h9' stroke='red' clip-path='url(#a)'/>"
        ));
        assert_eq!(flat, [], "no box to be a part of");
    }

    fn masked(mask: &str, content: &str) -> Vec<Item> {
        read(&format!(
            "<mask id='a' {mask}>{content}</mask><g mask='url(#a)'>{SHAPES}</g>"
        ))
    }

    #[test]
    fn a_mask_that_hides_nothing_is_left_out() {
        for (mask, content) in [
            (
                "style='mask-type:alpha'",
                "<path fill='#D9D9D9' d='M0 0h20v20H0z'/>",
            ),
            ("mask-type='alpha'", "<rect width='100%' height='100%'/>"),
            ("", "<path fill='white' d='M0 0h20v20H0z'/>"),
            ("fill='#fff'", "<path d='M0 0h20v20H0z'/>"),
        ] {
            let items = masked(mask, content);
            assert_eq!(items, read(SHAPES), "{mask} {content}");
        }
        let gray = masked("", "<path fill='#D9D9D9' d='M0 0h20v20H0z'/>");
        let [Item::Group(group)] = &gray[..] else {
            panic!("not a group: {gray:?}")
        };
        assert_eq!(group.stencils[0].kind, StencilKind::Luminance);
    }

    #[test]
    fn a_mask_of_nothing_shows_nothing_and_no_mask_shows_all() {
        assert_eq!(masked("", ""), []);
        assert_eq!(
            masked("x='50' width='1'", "<path fill='#fff' d='M0 0h9v9z'/>"),
            []
        );
        let none = read(&format!("<g mask='url(#b)'>{SHAPES}</g>"));
        assert_eq!(none, read(SHAPES));
    }

    #[test]
    fn a_mask_has_a_region() {
        const WHITE: &str = "<path fill='#fff' d='M-99 -99h200v200h-200z'/>";
        let with = |mask: &str, shape: &str| {
            read(&format!(
                "<mask id='a' {mask}>{WHITE}</mask><g mask='url(#a)'>{shape}</g>"
            ))
        };
        let square = "<path d='M5 5h10v10H5z'/>";
        let line = "<path stroke='red' stroke-width='8' d='M5 5h10v10H5z'/>";
        for mask in ["", "maskUnits='userSpaceOnUse'"] {
            assert_eq!(
                with(mask, square),
                read(square),
                "a tenth more on each side"
            );
        }
        for (mask, shape, wanted) in [
            ("", line, [[4.0, 4.0], [16.0, 16.0]]),
            (
                "x='.5' y='50%' width='1' height='1'",
                square,
                [[10.0, 10.0], [20.0, 20.0]],
            ),
            (
                "maskUnits='userSpaceOnUse' x='6' y='10%' width='50%' height='7'",
                square,
                [[6.0, 2.0], [16.0, 9.0]],
            ),
        ] {
            let found = match with(mask, shape).pop() {
                Some(Item::Group(group)) => group.area.expect("an area"),
                other => panic!("{mask}: not a group: {other:?}"),
            };
            let same = contains(found, wanted, 1e-3) && contains(wanted, found, 1e-3);
            assert!(same, "{mask}: {found:?}, not {wanted:?}");
        }
    }

    #[test]
    fn what_is_in_a_mask_looks_as_where_it_is_defined() {
        let svg = "<svg viewBox='0 0 20 20' fill='none' stroke='#fff'>
            <g stroke-width='3' display='none'><mask id='a'><path d='M0 0h9'/></mask></g>
            <g fill='red' stroke='none' mask='url(#a)'><path d='M0 0h9v9z'/></g></svg>";
        let items = Drawing::parse(svg).expect("a drawing").items;
        let [Item::Group(group)] = &items[..] else {
            panic!("not a group: {items:?}")
        };
        let [Item::Shape(line)] = &group.stencils[0].items[..] else {
            panic!("only a line: {group:?}")
        };
        assert_eq!(line.stroke.as_ref().map(|stroke| stroke.width), Some(3.0));
        assert_eq!(line.paint, Paint::Color([255; 3]));
    }

    #[test]
    fn a_mask_that_masks_itself_has_an_end() {
        let itself = "<g mask='url(#a)'><path fill='#fff' d='M0 0h9v9z'/></g>";
        assert_eq!(masked("", itself), [], "and shows nothing");
    }

    #[test]
    fn a_shape_that_is_not_solid_is_no_box() {
        let whole = Shape {
            steps: Vec::new(),
            map: Affine::default(),
            stroke: None,
            even_odd: false,
            paint: Paint::Ink,
            opacity: 1.0,
        };
        let mut corners = Vec::new();
        crate::path::push_rect([0.0; 2], [4.0; 2], [0.0; 2], &mut corners);
        let solid = Shape {
            steps: corners.clone(),
            ..whole.clone()
        };
        assert_eq!(solid.as_box(), Some([[0.0; 2], [4.0; 2]]));
        let faded = Shape {
            opacity: 0.9,
            ..solid.clone()
        };
        let painted = Shape {
            paint: Paint::Gradient(0),
            ..solid.clone()
        };
        corners.push(PathCommand::Line([9.0; 2]));
        let more = Shape {
            steps: corners,
            ..whole
        };
        for shape in [faded, painted, more] {
            assert_eq!(shape.as_box(), None, "{shape:?}");
        }
    }
}

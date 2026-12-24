//! Reads what cuts a group.

use super::style::PaintStyle;
use super::{MAX_DEPTH, SvgReader};
use crate::bounds::{Bounds, around, contains, intersection, union};
use crate::path::flatten_path;
use crate::{Affine, Group, Item, Point, Shape, Stencil};

const PARTS_OF_A_CURVE: f32 = 16.0;

impl SvgReader<'_> {
    pub(super) fn clip(&mut self, group: &mut Group, name: &str, style: &PaintStyle, deep: u32) {
        let named = self.defined.tag(name);
        let named = named.filter(|(tag, _)| tag.name == "clipPath" && deep < MAX_DEPTH);
        let Some((tag, mut rest)) = named else {
            return;
        };
        let mut map = style.map;
        if tag.get("clipPathUnits") == Some("objectBoundingBox") {
            let Some(unit) = unit_box(&group.items, &style.map) else {
                group.items.clear();
                return;
            };
            map = map.after(&unit);
        }
        let mut items = Vec::new();
        self.read_element(
            tag,
            &mut rest,
            &PaintStyle::of_clip(map),
            deep + 1,
            &mut items,
        );
        self.cut(group, items);
    }

    fn cut(&self, group: &mut Group, items: Vec<Item>) {
        let area = match &items[..] {
            [] => {
                group.items.clear();
                return;
            }
            [Item::Shape(shape)] => shape.as_box(),
            _ => None,
        };
        let Some(area) = area else {
            group.stencils.push(Stencil { items });
            return;
        };
        let [low, high] = self.view;
        let slack = 1e-3 * (high[0] - low[0]).max(high[1] - low[1]);
        if contains(area, self.view, slack) {
            return;
        }
        let around = group.area.unwrap_or(area);
        match intersection(around, area) {
            Some(both) => group.area = Some(both),
            None => group.items.clear(),
        }
    }
}

fn unit_box(items: &[Item], map: &Affine) -> Option<Affine> {
    let [low, high] = geometry_bounds(items, &map.inverse()?)?;
    let size = [high[0] - low[0], high[1] - low[1]];
    let has_area = size[0] > 0.0 && size[1] > 0.0;
    has_area.then_some(Affine([size[0], 0.0, 0.0, size[1], low[0], low[1]]))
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
    use crate::{Drawing, Paint, PathCommand};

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
            "{of_box}<circle cx='10' cy='10' r='4' stroke='red' clip-path='url(#a)'/>"
        ));
        let [low, high] = half.area.expect("a box");
        for (found, wanted) in [(low, [6.0, 6.0]), (high, [10.0, 14.0])] {
            let off = [0, 1].map(|side| (found[side] - wanted[side]).abs());
            assert!(off < [0.01; 2], "{found:?}, not {wanted:?}");
        }
        let flat = read(&format!(
            "{of_box}<path d='M0 5h9' stroke='red' clip-path='url(#a)'/>"
        ));
        assert_eq!(flat, [], "no box to be a part of");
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

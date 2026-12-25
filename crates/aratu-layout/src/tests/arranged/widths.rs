//! Elements whose width follows their height, so that an answer for one height is not good for another.

use std::rc::Rc;

use super::changes::{Story, WINDOW, plan};
use super::line::BOTH;
use crate::grid::Grid;
use crate::tests::Plan;
use crate::{Arrange, Axis, Children, Extent, Length, Room, Side, Size, StyleRef};

struct Square;

impl Arrange for Square {
    fn size(&self, room: Room, _: &mut Children<'_>) -> Size {
        match room.height() {
            Extent::Exact(height) => Size::new(height, height),
            _ => Size::new(10.0, 10.0),
        }
    }

    fn place(&self, _: Room, _: Size, _: &mut Children<'_>) {}
}

#[test]
fn an_element_as_wide_as_it_is_tall_is_so_at_any_height() {
    for rules in [None, Some(BOTH[0]), Some(BOTH[1])] {
        let around = |direction, child| Plan {
            rules,
            ..plan(direction, vec![child])
        };
        let square = plan(Axis::Vertical, Vec::new()).by(BOTH[1]);
        let inner = around(Axis::Horizontal, around(Axis::Horizontal, square));
        let inner = inner.with(Side::Height, Length::Points(40.0));
        let outer = around(Axis::Vertical, inner);
        let mut story = Story::new(around(Axis::Horizontal, outer));
        let square = story.plan.at(&[0, 0, 0, 0]).node;
        (story.live.tree).arrange(square, Some(Rc::new(Square)));
        for height in [40.0, 60.0] {
            story.restyle(&[0, 0], |style| {
                style.set(Side::Height, Length::Points(height));
            });
            let places = story.live.places(&story.plan, WINDOW, Grid::new(1.0));
            let widths = places[1..].iter().map(|place| place[2]);
            assert_eq!(widths.collect::<Vec<_>>(), [height; 4], "{rules:?}");
        }
    }
}

#[test]
fn an_element_as_wide_as_it_is_tall_is_so_once_its_height_is_known() {
    let square = plan(Axis::Vertical, Vec::new()).by(BOTH[1]);
    let tall = plan(Axis::Vertical, Vec::new()).with(Side::Height, Length::Points(40.0));
    let inner = plan(Axis::Horizontal, vec![square, tall]).growing();
    let mut story = Story::new(plan(Axis::Vertical, vec![inner]));
    let square = story.plan.at(&[0, 0]).node;
    (story.live.tree).arrange(square, Some(Rc::new(Square)));
    for (height, width) in [(Length::Auto, 10.0), (Length::Points(40.0), 40.0)] {
        story.restyle(&[], |style| style.set(Side::Height, height));
        let places = story.live.places(&story.plan, WINDOW, Grid::new(1.0));
        assert_eq!(places[2], [0.0, 0.0, width, 40.0]);
    }
}

struct Folds;

impl Arrange for Folds {
    fn size(&self, room: Room, _: &mut Children<'_>) -> Size {
        match room.height() {
            Extent::Exact(height) | Extent::AtMost(height) if height < 60.0 => {
                Size::new(20.0, 30.0)
            }
            _ => Size::new(10.0, 60.0),
        }
    }

    fn place(&self, _: Room, _: Size, _: &mut Children<'_>) {}
}

struct AsWideAsContent;

impl Arrange for AsWideAsContent {
    fn size(&self, room: Room, children: &mut Children<'_>) -> Size {
        let child = children.first().expect("a child");
        Size::new(children.content_size(child, room).width, 40.0)
    }

    fn wraps_content(&self) -> bool {
        true
    }

    fn is_as_wide_at_any_height(&self, _: StyleRef<'_>) -> bool {
        true
    }

    fn place(&self, _: Room, _: Size, _: &mut Children<'_>) {}
}

struct AtLastIn(Extent);

impl Arrange for AtLastIn {
    fn size(&self, _: Room, children: &mut Children<'_>) -> Size {
        let child = children.first().expect("a child");
        children.content_size(child, Room::new(Extent::Free, self.0));
        children.content_size(child, Room::new(Extent::Free, Extent::AtMost(40.0)))
    }

    fn place(&self, _: Room, _: Size, _: &mut Children<'_>) {}
}

#[test]
fn an_element_is_asked_again_in_less_room_if_a_width_in_it_follows_that() {
    for first in [Extent::Free, Extent::AtMost(400.0)] {
        let around = |child| plan(Axis::Horizontal, vec![child]).by(BOTH[1]);
        let folds = plan(Axis::Vertical, Vec::new()).by(BOTH[1]);
        let mut story = Story::new(around(around(around(folds))));
        let nodes = [&[0][..], &[0, 0], &[0, 0, 0]].map(|path| story.plan.at(path).node);
        let rules: [Rc<dyn Arrange>; 3] = [
            Rc::new(AtLastIn(first)),
            Rc::new(AsWideAsContent),
            Rc::new(Folds),
        ];
        for (node, rules) in nodes.into_iter().zip(rules) {
            story.live.tree.arrange(node, Some(rules));
        }
        story.live.places(&story.plan, WINDOW, Grid::new(1.0));
        assert_eq!(story.live.tree.rect(nodes[0])[2], 20.0, "{first:?}");
    }
}

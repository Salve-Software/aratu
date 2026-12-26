//! Changes after which an answer that was kept is not the one of a new tree.

use std::rc::Rc;

use super::line::{BOTH, Line};
use super::places_with_no_answers_kept;
use crate::grid::Grid;
use crate::tests::{LiveTree, Plan, are_near};
use crate::{Align, Arrange, Axis, Children, Extent, Inside, Length, Room, Side, Size, Style};

pub(super) const WINDOW: [f32; 2] = [300.0, 400.0];

pub(super) struct Story {
    pub(super) live: LiveTree,
    pub(super) plan: Plan,
}

pub(super) fn plan(direction: Axis, children: Vec<Plan>) -> Plan {
    Plan {
        style: Style::new(direction),
        children,
        ..Plan::default()
    }
}

fn text(words: &[f32]) -> Plan {
    Plan {
        words: words.to_vec(),
        ..plan(Axis::Vertical, Vec::new())
    }
}

impl Plan {
    pub(super) fn by(mut self, rules: Line) -> Self {
        self.rules = Some(rules);
        self
    }

    pub(super) fn growing(mut self) -> Self {
        self.style.grow = 1.0;
        self
    }

    pub(super) fn with(mut self, side: Side, length: Length) -> Self {
        self.style.set(side, length);
        self
    }

    pub(super) fn at(&mut self, path: &[usize]) -> &mut Self {
        path.iter().fold(self, |it, child| &mut it.children[*child])
    }
}

impl Story {
    pub(super) fn new(mut plan: Plan) -> Self {
        let mut live = LiveTree::default();
        live.plant(&mut plan);
        let mut story = Self { live, plan };
        story.compare("at first");
        story
    }

    fn compare(&mut self, when: &str) {
        let grid = Grid::new(1.0);
        let changed = self.live.places(&self.plan, WINDOW, grid);
        let fresh = places_with_no_answers_kept(&self.plan, WINDOW, grid);
        assert!(are_near(&changed, &fresh), "{when}: {changed:?} {fresh:?}");
    }

    pub(super) fn restyle(&mut self, path: &[usize], change: impl FnOnce(&mut Style)) {
        let it = self.plan.at(path);
        change(&mut it.style);
        self.live.tree.restyle(it.node, it.style);
    }

    fn say(&mut self, path: &[usize], words: &[f32]) {
        let it = self.plan.at(path);
        it.words = words.to_vec();
        self.live.words.of[it.node] = words.to_vec();
        self.live.tree.mark_dirty(it.node);
    }

    fn pop(&mut self, path: &[usize]) {
        let child = self.plan.at(path).children.pop();
        self.live.uproot(&child.expect("a child"));
    }

    fn append(&mut self, path: &[usize], mut child: Plan) {
        let node = self.live.plant(&mut child);
        let it = self.plan.at(path);
        self.live.tree.append(it.node, node);
        it.children.push(child);
    }
}

#[test]
fn an_element_that_was_given_its_size_is_asked_again_once_that_matters() {
    for rules in BOTH {
        let inner = plan(Axis::Vertical, vec![text(&[20.0])]).growing();
        let outer = plan(Axis::Vertical, vec![inner]).by(rules).growing();
        let outer = outer.with(Side::Width, Length::Points(300.0));
        let mut story = Story::new(plan(Axis::Vertical, vec![outer]));
        story.restyle(&[], |style| style.set(Side::Height, Length::Points(10.0)));
        story.compare("with its own height");
        story.live.tree.mark_dirty(story.plan.at(&[0]).node);
        story.compare("after it was asked again");
        let half = Length::Fraction(0.5);
        story.restyle(&[0, 0, 0], |style| style.set(Side::Height, half));
        story.compare("with half of that in it");
        assert_eq!(story.live.tree.rect(story.plan.at(&[0, 0, 0]).node)[3], 5.0);
    }
}

#[test]
fn what_comes_into_an_empty_element_has_the_room_that_it_is_in() {
    let growing = || plan(Axis::Vertical, Vec::new()).growing();
    for rules in BOTH {
        let inner = plan(Axis::Vertical, vec![growing()]).by(rules).growing();
        let least = inner.with(Side::MinHeight, Length::Points(10.0));
        let around = plan(Axis::Vertical, vec![least]);
        let mut story = Story::new(around.with(Side::Height, Length::Points(10.0)));
        story.pop(&[0]);
        story.compare("with nothing in it");
        story.restyle(&[], |style| style.set(Side::Height, Length::Auto));
        story.compare("without a height around");
        story.append(&[0], growing());
        story.compare("with a child again");
    }
}

#[test]
fn a_text_with_a_greatest_width_is_measured_again_in_less_room() {
    for rules in BOTH {
        let most = text(&[39.0, 46.0]).with(Side::MaxWidth, Length::Points(50.0));
        let inner = plan(Axis::Vertical, vec![most]);
        let outer = plan(Axis::Vertical, vec![inner]).by(rules);
        let mut story = Story::new(plan(Axis::Horizontal, vec![outer]).by(rules));
        story.restyle(&[], |style| {
            style.direction = Axis::Vertical;
            style.align = Align::Start;
        });
        story.compare("with an end to the room");
    }
}

#[test]
fn an_element_that_got_more_than_it_took_shares_that_once_it_is_its_own() {
    for rules in BOTH {
        let growing = plan(Axis::Vertical, Vec::new()).growing();
        let inner = plan(Axis::Vertical, vec![growing]).by(rules);
        let inner = inner.with(Side::Height, Length::Fraction(0.25));
        let inner = inner.with(Side::MinHeight, Length::Points(30.0));
        let mut story = Story::new(plan(Axis::Vertical, vec![inner]));
        story.restyle(&[], |style| style.set(Side::Height, Length::Points(100.0)));
        story.compare("with a height around");
        assert_eq!(story.live.tree.rect(story.plan.at(&[0, 0]).node)[3], 30.0);
    }
}

struct AtEach([f32; 3]);

impl Arrange for AtEach {
    fn size(&self, _: Room, children: &mut Children<'_>) -> Size {
        let child = children.first().expect("a child");
        let rooms = self.0.map(Room::of_width);
        let heights = rooms.map(|room| children.measure(child, room).height);
        Size::new(100.0, heights.iter().sum())
    }

    fn place(&self, _: Room, _: Size, children: &mut Children<'_>) {
        let child = children.first().expect("a child");
        children.place(child, [0.0, 0.0, 100.0, 10.0]);
    }
}

#[test]
fn a_text_that_was_measured_at_many_widths_is_measured_again_at_all_of_them() {
    let inner = plan(Axis::Vertical, Vec::new()).by(BOTH[0]);
    let mut story = Story::new(plan(Axis::Vertical, vec![inner]));
    let node = story.plan.at(&[0]).node;
    let rules = Rc::new(AtEach([25.0, 50.0, 100.0]));
    story.live.tree.arrange(node, Some(rules));
    story.append(&[0], text(&[0.0]));
    for (words, height) in [(&[20.0, 20.0][..], 40.0), (&[20.0], 30.0)] {
        story.say(&[0, 0], words);
        story.live.places(&story.plan, WINDOW, Grid::new(1.0));
        assert_eq!(story.live.tree.rect(node)[3], height);
    }
}

struct FromLeft(f32);

impl Arrange for FromLeft {
    fn size(&self, _: Room, _: &mut Children<'_>) -> Size {
        WINDOW.into()
    }

    fn place(&self, _: Room, _: Size, children: &mut Children<'_>) {
        let width = 977.5 / 3.5;
        let child = children.first().expect("a child");
        children.place_in(child, Room::of_width(width), [self.0, 0.0, width, 80.0]);
    }
}

#[test]
fn what_is_in_an_element_is_as_wide_as_it_to_the_pixel_wherever_that_is() {
    for rules in BOTH {
        let inner = plan(Axis::Vertical, vec![text(&[20.0])]).by(rules);
        let mut story = Story::new(plan(Axis::Vertical, vec![inner]));
        for (left, width) in [(0.0, 978.0), (3.0, 977.0)] {
            let around = Rc::new(FromLeft(left));
            (story.live.tree).arrange(story.plan.node, Some(around));
            let places = story.live.places(&story.plan, WINDOW, Grid::new(3.5));
            let widths = [places[1][2], places[2][2]].map(|width| (width * 3.5).round());
            assert_eq!(widths, [width; 2]);
        }
    }
}

struct Fills;

impl Arrange for Fills {
    fn size(&self, room: Room, _: &mut Children<'_>) -> Size {
        match room.width() {
            Extent::Exact(width) | Extent::AtMost(width) => Size::new(width, 10.0),
            Extent::Least | Extent::Free => Size::new(50.0, 10.0),
        }
    }

    fn place(&self, _: Room, _: Size, _: &mut Children<'_>) {}
}

#[test]
fn an_element_that_fills_its_room_is_asked_again_once_that_has_an_end() {
    let inner = plan(Axis::Vertical, Vec::new()).by(BOTH[0]);
    let mut story = Story::new(plan(Axis::Horizontal, vec![inner]).by(BOTH[0]));
    let node = story.plan.children[0].node;
    story.live.tree.arrange(node, Some(Rc::new(Fills)));
    let width_of_inner = |story: &mut Story| {
        story.live.places(&story.plan, WINDOW, Grid::new(1.0));
        story.live.tree.rect(node)[2]
    };
    assert_eq!(width_of_inner(&mut story), 50.0);
    story.restyle(&[], |style| {
        style.direction = Axis::Vertical;
        style.align = Align::Start;
    });
    assert_eq!(width_of_inner(&mut story), 300.0);
}

#[test]
fn an_element_knows_what_was_put_in_it() {
    let sized = text(&[20.0]).with(Side::Width, Length::Points(20.0));
    let inner = plan(Axis::Horizontal, vec![sized]);
    let mut story = Story::new(plan(Axis::Vertical, vec![inner]).by(BOTH[0]));
    let known = |story: &Story| story.live.tree.rules.inside(story.plan.node);
    let mut inside = Inside::default();
    assert_eq!(known(&story), inside);
    story.restyle(&[0, 0], |style| style.grow = 1.0);
    inside.has_flexible = [true, false];
    assert_eq!(known(&story), inside);
    story.restyle(&[0], |style| style.direction = Axis::Vertical);
    inside.has_flexible = [true, true];
    assert_eq!(known(&story), inside);
    let half = plan(Axis::Vertical, Vec::new()).with(Side::Width, Length::Fraction(0.5));
    story.append(&[0], half);
    inside.has_fractions = true;
    assert_eq!(known(&story), inside);
    let other = plan(Axis::Vertical, Vec::new());
    story.append(&[0], other.by(BOTH[0]));
    inside.has_width_by_height = true;
    assert_eq!(known(&story), inside);
}

#[test]
fn a_child_grows_into_what_its_margins_take_from_a_box_that_has_only_its_padding() {
    for rules in BOTH {
        let mut child = text(&[200.0, 200.0]).growing();
        for (side, margin) in [(Side::MarginTop, -11.0), (Side::MarginBottom, -10.0)] {
            child.style.set(side, Length::Points(margin));
        }
        let mut inner = plan(Axis::Vertical, vec![child]);
        inner.style.set_padding([0.0, 15.5, 0.0, 5.5]);
        let screen = plan(Axis::Vertical, vec![inner]).by(rules);
        let screen = screen.with(Side::Width, Length::Points(300.0));
        let mut story = Story::new(screen.with(Side::Height, Length::Points(400.0)));
        assert_eq!(story.live.tree.rect(story.plan.at(&[0, 0]).node)[3], 21.0);
    }
}

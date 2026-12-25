//! Changes after which an answer that was kept is not the one of a new tree.

use std::rc::Rc;

use super::places_with_no_answers_kept;
use crate::grid::Grid;
use crate::tests::{LiveTree, Plan, are_near};
use crate::{Align, Arrange, Axis, Children, Extent, Length, Room, Side, Style};

const WINDOW: [f32; 2] = [300.0, 400.0];

struct Story {
    live: LiveTree,
    plan: Plan,
}

fn plan(direction: Axis, children: Vec<Plan>) -> Plan {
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
    fn by_rules(mut self) -> Self {
        self.arranged = true;
        self
    }

    fn growing(mut self) -> Self {
        self.style.grow = 1.0;
        self
    }

    fn with(mut self, side: Side, length: Length) -> Self {
        self.style.set(side, length);
        self
    }

    fn at(&mut self, path: &[usize]) -> &mut Self {
        path.iter().fold(self, |it, child| &mut it.children[*child])
    }
}

impl Story {
    fn new(mut plan: Plan) -> Self {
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

    fn restyle(&mut self, path: &[usize], change: impl FnOnce(&mut Style)) {
        let it = self.plan.at(path);
        change(&mut it.style);
        self.live.tree.restyle(it.node, it.style);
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
    let inner = plan(Axis::Vertical, vec![text(&[20.0])]).growing();
    let outer = plan(Axis::Vertical, vec![inner]).by_rules().growing();
    let mut story = Story::new(plan(Axis::Vertical, vec![outer]));
    story.restyle(&[], |style| style.set(Side::Height, Length::Points(10.0)));
    story.compare("with its own height");
    let half = Length::Fraction(0.5);
    story.restyle(&[0, 0, 0], |style| style.set(Side::Height, half));
    story.compare("with half of that in it");
    assert_eq!(story.live.tree.rect(story.plan.at(&[0, 0, 0]).node)[3], 5.0);
}

#[test]
fn what_comes_into_an_empty_element_has_the_room_that_it_is_in() {
    let growing = || plan(Axis::Vertical, Vec::new()).growing();
    let inner = plan(Axis::Vertical, vec![growing()]).by_rules().growing();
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

#[test]
fn a_text_with_a_greatest_width_is_measured_again_in_less_room() {
    let most = text(&[39.0, 46.0]).with(Side::MaxWidth, Length::Points(50.0));
    let inner = plan(Axis::Vertical, vec![most]);
    let outer = plan(Axis::Vertical, vec![inner]).by_rules();
    let mut story = Story::new(plan(Axis::Horizontal, vec![outer]).by_rules());
    story.restyle(&[], |style| {
        style.direction = Axis::Vertical;
        style.align = Align::Start;
    });
    story.compare("with an end to the room");
}

struct Fills;

impl Arrange for Fills {
    fn size(&self, room: Room, _: &mut Children<'_>) -> [f32; 2] {
        match room.width {
            Extent::Exact(width) | Extent::AtMost(width) => [width, 10.0],
            Extent::Least | Extent::Free => [50.0, 10.0],
        }
    }

    fn place(&self, _: Room, _: [f32; 2], _: &mut Children<'_>) {}
}

#[test]
fn an_element_that_fills_its_room_is_asked_again_once_that_has_an_end() {
    let inner = plan(Axis::Vertical, Vec::new()).by_rules();
    let mut story = Story::new(plan(Axis::Horizontal, vec![inner]).by_rules());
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
    let inner = plan(Axis::Horizontal, vec![text(&[20.0])]);
    let mut story = Story::new(plan(Axis::Vertical, vec![inner]).by_rules());
    let known = |story: &Story| {
        let inside = story.live.tree.rules.inside(story.plan.node);
        (inside.has_fractions, inside.has_flexible)
    };
    assert_eq!(known(&story), (false, [false; 2]));
    story.restyle(&[0, 0], |style| style.grow = 1.0);
    assert_eq!(known(&story), (false, [true, false]));
    story.restyle(&[0], |style| style.direction = Axis::Vertical);
    assert_eq!(known(&story), (false, [true, true]));
    let half = Length::Fraction(0.5);
    story.append(
        &[0],
        plan(Axis::Vertical, Vec::new()).with(Side::Width, half),
    );
    assert_eq!(known(&story), (true, [true, true]));
}

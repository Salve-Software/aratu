//! Elements whose children go where rules of the app say.

use std::cell::Cell;
use std::rc::Rc;

use super::RED;
use crate::arrange::{Arrange, Children, Extent, Room, Size};
use crate::{Headless, Node, Template, column, element_ref, row};

const TALL: [f32; 5] = [60.0, 20.0, 30.0, 40.0, 10.0];
const IN_TWO: [[f32; 2]; 5] = [
    [0.0, 0.0],
    [100.0, 0.0],
    [100.0, 20.0],
    [100.0, 50.0],
    [0.0, 60.0],
];

#[derive(Default)]
struct Masonry {
    columns: usize,
    asked: Rc<Cell<usize>>,
}

pub(super) fn masonry(columns: usize) -> Rc<dyn Arrange> {
    let asked = Rc::default();
    Rc::new(Masonry { columns, asked })
}

impl Masonry {
    fn frames(&self, width: f32, children: &mut Children<'_>) -> (Vec<[f32; 4]>, f32) {
        let wide = width / self.columns as f32;
        let mut ends = vec![0.0; self.columns];
        let frames = children.all().into_iter().map(|child| {
            let tall = children.size(child, Room::of_width(wide)).height;
            let shortest = ends.iter().copied().fold(f32::INFINITY, f32::min);
            let at = ends.iter().position(|end| *end == shortest);
            let at = at.expect("the shortest is one of them");
            ends[at] += tall;
            [wide * at as f32, shortest, wide, tall]
        });
        (frames.collect(), ends.into_iter().fold(0.0, f32::max))
    }
}

impl Arrange for Masonry {
    fn size(&self, room: Room, children: &mut Children<'_>) -> Size {
        self.asked.set(self.asked.get() + 1);
        let width = match room.width() {
            Extent::Exact(width) | Extent::AtMost(width) => width,
            Extent::Least | Extent::Free => 200.0,
        };
        Size::new(width, self.frames(width, children).1)
    }

    fn place(&self, _: Room, size: Size, children: &mut Children<'_>) {
        let frames = self.frames(size.width, children).0;
        for (child, frame) in children.all().into_iter().zip(frames) {
            children.place(child, frame);
        }
    }
}

struct Screen {
    app: Headless,
    wall: Node,
    cards: [Node; TALL.len()],
    below: Node,
}

impl Screen {
    fn new(rules: Rc<dyn Arrange>) -> Self {
        Self::with(Node::new(column().arrange(rules)))
    }

    fn with(wall: Node) -> Self {
        let all = element_ref();
        let mut app = Headless::new(200.0, 400.0, 1.0, move || column().reference(all));
        let all = all.node().expect("it is mounted");
        let block = |height: f32| Node::new(row().height(height).background(RED));
        let cards = TALL.map(block);
        let below = block(10.0);
        for card in cards {
            wall.append(card);
        }
        all.append(wall);
        all.append(below);
        app.settle();
        Self {
            app,
            wall,
            cards,
            below,
        }
    }

    fn corners(&self) -> [[f32; 2]; TALL.len()] {
        self.cards.map(|card| {
            let frame = card.frame().expect("it is alive");
            [frame.x, frame.y]
        })
    }
}

fn below_each_other(gap: f32) -> [[f32; 2]; TALL.len()] {
    let mut end = 0.0;
    TALL.map(|height| {
        let top = end;
        end += height + gap;
        [0.0, top]
    })
}

#[test]
fn an_element_puts_its_children_where_the_rules_of_the_app_say() {
    let screen = Screen::new(masonry(2));
    assert_eq!(screen.corners(), IN_TWO);
    assert_eq!(screen.wall.frame().map(|frame| frame.h), Some(90.0));
    assert_eq!(screen.below.frame().map(|frame| frame.y), Some(90.0));
}

#[test]
fn rules_are_asked_again_only_about_what_changed() {
    let rules = Masonry {
        columns: 2,
        ..Masonry::default()
    };
    let asked = rules.asked.clone();
    let mut screen = Screen::new(Rc::new(rules));
    let first = asked.get();
    screen.below.set_layout(|below| below.height(20.0));
    screen.app.settle();
    assert_eq!(asked.get(), first);
    screen.cards[0].set_layout(|card| card.height(10.0));
    screen.app.settle();
    assert!(asked.get() > first);
    assert_eq!(screen.corners()[4], [0.0, 40.0]);
    assert_eq!(screen.below.frame().map(|frame| frame.y), Some(60.0));
}

#[test]
fn an_element_changes_its_rules_when_it_is_described_again() {
    let screen = Screen::new(masonry(2));
    screen.wall.describe(column().arrange(masonry(1)));
    assert_eq!(screen.corners(), below_each_other(0.0));
    screen.wall.describe(column().gap(5.0));
    assert_eq!(screen.corners(), below_each_other(5.0));
    screen.wall.set_layout(|wall| wall.arrange(masonry(2)));
    assert_eq!(screen.corners(), IN_TWO);
    screen.wall.set_layout(|wall| wall.padding(0.0));
    assert_eq!(screen.corners(), IN_TWO);
}

#[test]
fn a_copy_of_a_template_has_the_rules_of_what_was_copied() {
    let template = Template::new(column().arrange(masonry(2)));
    assert_eq!(Screen::with(template.copy()).corners(), IN_TWO);
}

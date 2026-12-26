//! What moves in an element that did not change and stays as large.

use std::rc::Rc;

use aratu_layout::{Length, Side};
use aratu_scene::{Rect, Scene};

use super::RED;
use crate::arrange::{Arrange, Children, Extent, Room, Size};
use crate::host::flush::flush;
use crate::{Align, Element, ElementRef, column, element_ref, mount, row};

const VIEW: [f32; 2] = [200.0, 400.0];

struct Screen {
    scene: Scene,
    around: ElementRef,
}

impl Screen {
    fn new(content: Element) -> Self {
        let (mut scene, around) = (Scene::new(), element_ref());
        let content = column().reference(around).child(content);
        let root = row().align(Align::Start).child(content);
        mount(&mut scene, root, VIEW[0], VIEW[1], 1.0);
        Self { scene, around }
    }

    fn painted(&self) -> Vec<[f32; 4]> {
        let layers = self.scene.order().iter().map(|id| &self.scene[*id].quads);
        let rects = layers.flat_map(|quads| quads.rects());
        rects.map(|Rect { x, y, w, h }| [*x, *y, *w, *h]).collect()
    }

    fn around(&mut self, change: impl FnOnce(Element) -> Element) {
        let around = self.around.node().expect("it is mounted");
        around.set_layout(change);
        flush(&mut self.scene, VIEW[0], VIEW[1], 1.0);
    }
}

#[test]
fn a_part_of_a_height_is_painted_once_that_is_given() {
    let half = row().width(10.0).background(RED);
    let half = half.length(Side::Height, Length::Fraction(0.5));
    let grows = column().grow(1.0).child(row().height(100.0)).child(half);
    let mut screen = Screen::new(grows);
    assert_eq!(screen.painted(), [[0.0, 100.0, 10.0, 0.0]]);
    screen.around(|around| around.height(100.0));
    assert_eq!(screen.painted(), [[0.0, 100.0, 10.0, 50.0]]);
}

#[test]
fn a_padding_that_follows_the_width_around_moves_what_is_in_it() {
    let padded = column().size(80.0, 80.0);
    let padded = padded.length(Side::PaddingLeft, Length::Fraction(0.1));
    let mut screen = Screen::new(padded.child(row().size(10.0, 10.0).background(RED)));
    for (width, left) in [(100.0, 10.0), (150.0, 15.0), (120.0, 12.0)] {
        screen.around(|around| around.width(width));
        assert_eq!(screen.painted(), [[left, 0.0, 10.0, 10.0]]);
    }
}

// Puts what is in it at the bottom of a height that it is given, and at the top of its own.
struct Sinks;

impl Arrange for Sinks {
    fn size(&self, room: Room, _: &mut Children<'_>) -> Size {
        let height = match room.height() {
            Extent::Exact(height) => height,
            _ => 40.0,
        };
        Size::new(50.0, height)
    }

    fn place(&self, room: Room, size: Size, children: &mut Children<'_>) {
        let is_given = matches!(room.height(), Extent::Exact(_));
        for child in children.all() {
            let top = if is_given { size.height - 10.0 } else { 0.0 };
            children.place(child, [0.0, top, 10.0, 10.0]);
        }
    }
}

#[test]
fn rules_that_mind_a_height_that_is_given_move_what_is_in_them() {
    let sinks = column().grow(1.0).arrange(Rc::new(Sinks));
    let mut screen = Screen::new(sinks.child(row().background(RED)));
    assert_eq!(screen.painted(), [[0.0, 0.0, 10.0, 10.0]]);
    screen.around(|around| around.height(40.0));
    assert_eq!(screen.painted(), [[0.0, 30.0, 10.0, 10.0]]);
}

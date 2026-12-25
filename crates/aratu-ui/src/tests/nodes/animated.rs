//! What an element does by itself, as the spring of its layout, along with what is done to it by hand.

use aratu_scene::Rect;

use super::super::shared_elements::boxes;
use super::super::{BLUE, GREEN, RED, quad_at};
use super::screen;
use crate::{Element, Headless, Node, Rgba, Spring, column};

const FRAME: f64 = 1.0 / 60.0;

fn places(app: &Headless, color: Rgba) -> Vec<Rect> {
    let shown = boxes(app.scene(), color);
    shown.iter().map(|(_, place)| *place).collect()
}

fn place(app: &Headless, color: Rgba) -> Rect {
    let places = places(app, color);
    assert_eq!(places.len(), 1, "one shows: {places:?}");
    places[0]
}

fn square(x: f32, y: f32, side: f32) -> Rect {
    Rect::new(x, y, side, side)
}

fn plain(place: Rect, color: Rgba) -> Element {
    let sized = column().absolute().left(place.x).top(place.y);
    sized.size(place.w, place.h).background(color)
}

#[test]
fn what_a_box_that_sprang_gets_later_is_painted_in_its_order() {
    let (mut app, all) = screen();
    let springing = |place| plain(place, BLUE).animate_layout(Spring::default());
    let card = Node::new(springing(square(0.0, 0.0, 50.0)));
    let (inner, picture) = (Node::new(column().size(20.0, 20.0)), Node::new(column()));
    card.append(inner);
    card.append(picture);
    all.append(card);
    app.settle();
    card.describe(springing(square(0.0, 0.0, 200.0)));
    app.advance(4.0 * FRAME);
    inner.set_background(RED);
    app.advance(FRAME);
    assert_eq!(place(&app, RED), square(0.0, 0.0, 20.0));
    app.settle();
    let on_top = |app: &Headless| quad_at(app.scene(), 10.0, 10.0).1.fill;
    assert_eq!(on_top(&app), RED);
    card.set_background(Rgba::TRANSPARENT);
    app.settle();
    card.set_background(GREEN);
    app.settle();
    assert_eq!(on_top(&app), RED);
}

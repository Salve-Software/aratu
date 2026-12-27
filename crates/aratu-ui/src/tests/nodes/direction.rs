//! A node runs from the side that what it is in runs from, wherever it was before.

use super::super::RED;
use super::screen;
use crate::canvas::canvas;
use crate::host::environment;
use crate::{Corners, Headless, Node, column, row, show, signal};

fn tag() -> Node {
    let tag = row().size(100.0, 20.0).background(RED);
    Node::new(tag.radius(10.0).corners(Corners::LEFT))
}

fn is_round_at(app: &mut Headless, tag: Node) -> [bool; 2] {
    app.settle();
    let frame = tag.frame().expect("it is shown");
    let picture = app.picture();
    [frame.x, frame.x + frame.w - 1.0].map(|x| {
        let at = frame.y as usize * picture.width() as usize + x as usize;
        picture.pixels()[at * 4..][..3] != [255, 0, 0]
    })
}

#[test]
fn a_node_that_moves_runs_as_what_it_moves_to() {
    let (mut app, all) = screen();
    let (tag, holder) = (tag(), Node::new(column().right_to_left()));
    all.append(holder);
    holder.append(tag);
    assert_eq!(is_round_at(&mut app, tag), [false, true]);
    all.append(tag);
    holder.remove();
    assert_eq!(is_round_at(&mut app, tag), [true, false]);
}

#[test]
fn a_node_that_waited_aside_runs_as_what_it_comes_back_to() {
    let (mut app, all) = screen();
    let (tag, is_open) = (tag(), signal(true));
    let content = move || column().right_to_left().node(tag);
    all.append(Node::new(show(move || is_open.get(), content)));
    assert_eq!(is_round_at(&mut app, tag), [false, true]);
    is_open.set(false);
    app.settle();
    all.append(tag);
    assert_eq!(is_round_at(&mut app, tag), [true, false]);
}

#[test]
fn what_is_on_a_canvas_goes_to_the_other_side_once_that_is_a_row() {
    let (mut app, all) = screen();
    environment::set_right_to_left(true);
    let holder = Node::new(canvas(|_| {}).size(200.0, 40.0));
    let mark = Node::new(row().size(10.0, 10.0));
    holder.append(mark);
    all.append(holder);
    app.settle();
    let left = || mark.frame().map(|frame| frame.x);
    assert_eq!(left(), Some(190.0));
    holder.describe(row().size(200.0, 40.0));
    assert_eq!(left(), Some(0.0), "before it is drawn");
    app.settle();
    assert_eq!(left(), Some(0.0));
}

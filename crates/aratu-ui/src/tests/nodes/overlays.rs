//! An overlay that is a node has a place in the tree as any other, and shows over the whole app.

use super::super::{BLUE, GREEN, RED, quad_at};
use super::{card, screen};
use crate::host::memory::nodes_in_use;
use crate::{Element, Headless, Node, Rgba, column, overlay, row, show, signal};

fn band(top: f32, color: Rgba) -> Element {
    let shape = column().absolute().left(0.0).right(0.0).height(50.0);
    shape.top(top).background(color)
}

fn sheet(top: f32, color: Rgba) -> Node {
    Node::new(overlay(|| true, move || band(top, color)))
}

fn fill(app: &Headless, y: f32) -> Option<Rgba> {
    app.scene().hit_test(50.0, y)?;
    Some(quad_at(app.scene(), 50.0, y).1.fill)
}

#[test]
fn those_put_one_after_the_other_are_all_shown() {
    let (mut app, all) = screen();
    let [one, two] = [sheet(100.0, RED), sheet(130.0, BLUE)];
    let page = card(80.0);
    for node in [page, one, two] {
        all.append(node);
        app.settle();
    }
    let fills = |app: &Headless| [105.0, 140.0, 175.0].map(|y| fill(app, y));
    assert_eq!(fills(&app), [Some(RED), Some(BLUE), Some(BLUE)]);
    assert_eq!(page.frame().map(|frame| frame.y), Some(0.0));
    two.remove();
    app.settle();
    assert_eq!(fills(&app), [Some(RED), Some(RED), None]);
}

#[test]
fn it_has_a_place_among_its_siblings() {
    let (mut app, all) = screen();
    app.settle();
    let before = nodes_in_use();
    let [over, page, late] = [sheet(200.0, GREEN), card(80.0), card(20.0)];
    all.append(over);
    all.append(page);
    app.settle();
    all.insert_before(late, over);
    app.settle();
    let tops = [late, page].map(|node| node.frame().map(|frame| frame.y));
    assert_eq!(tops, [Some(0.0), Some(20.0)]);
    let inner = Node::new(column());
    all.append(inner);
    inner.append(over);
    app.settle();
    assert_eq!(fill(&app, 210.0), Some(GREEN));
    for node in [inner, page, late] {
        node.remove();
    }
    app.settle();
    assert_eq!((fill(&app, 210.0), over.is_alive()), (None, false));
    assert_eq!(nodes_in_use(), before + 1, "but for where overlays are");
}

#[test]
fn what_is_told_to_it_is_told_to_what_it_shows() {
    let (mut app, all) = screen();
    let is_open = signal(false);
    let dialog = move || overlay(move || is_open.get(), || band(200.0, GREEN));
    let over = Node::new(dialog());
    over.set_background(RED);
    all.append(over);
    app.settle();
    assert_eq!(fill(&app, 10.0), None);
    is_open.set(true);
    app.settle();
    assert_eq!([10.0, 210.0].map(|y| fill(&app, y)), [RED, GREEN].map(Some));
    assert_eq!(over.frame().map(|frame| frame.h), Some(400.0));
    over.describe(dialog().background(BLUE));
    app.settle();
    assert_eq!(
        [10.0, 210.0].map(|y| fill(&app, y)),
        [BLUE, GREEN].map(Some)
    );
    is_open.set(false);
    app.settle();
    assert_eq!(fill(&app, 10.0), None);
}

#[test]
fn it_goes_and_comes_with_the_view_that_has_it() {
    let is_open = signal(true);
    let over = sheet(200.0, GREEN);
    let mut app = Headless::new(400.0, 400.0, 1.0, move || {
        let content = move || row().size(10.0, 10.0).node(over);
        column().fill().child(show(move || is_open.get(), content))
    });
    for is_shown in [true, false, true] {
        is_open.set(is_shown);
        app.settle();
        assert_eq!(fill(&app, 210.0), is_shown.then_some(GREEN));
    }
}

#[test]
#[should_panic(expected = "is its own")]
fn it_takes_no_node() {
    sheet(0.0, RED).append(card(10.0));
}

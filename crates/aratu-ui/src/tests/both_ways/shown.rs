//! What is drawn and revealed of content that scrolls both ways.

use std::time::Duration;

use aratu_scene::{Layer, Rect, Scene};
use aratu_shell::AccessAction;

use super::{CELL, VIEW, cell, corner, now, open, swipe, table, with_thumbs};
use crate::host::{access, flush, scrolling, testing};
use crate::{
    Element, Headless, Node, Rgba, column, element_ref, mount, row, scroll, signal, text_input,
};

pub(super) const BLUE: Rgba = Rgba::rgb(0, 0, 255);

// The one at the bottom first, then the one at the right.
pub(super) fn thumbs(scene: &Scene) -> Vec<&Layer> {
    let layers = scene.order().iter().map(|layer| &scene[*layer]);
    let is_thumb = |layer: &&Layer| layer.quads.styles().iter().any(|quad| quad.fill == BLUE);
    let mut thumbs: Vec<&Layer> = layers.filter(is_thumb).collect();
    thumbs.sort_by_key(|thumb| thumb.quads.rects()[0].h > 3.0);
    thumbs
}

pub(super) fn place(thumb: &Layer) -> Rect {
    let ([x, y], rect) = (thumb.offset(), thumb.quads.rects()[0]);
    rect.at(rect.x + x, rect.y + y)
}

fn letters(app: &Headless) -> usize {
    let layers = app.scene().layers().iter();
    let seen = |rects: &[Rect]| rects.iter().filter(|rect| rect.w > 0.0).count();
    layers.map(|layer| seen(layer.glyphs.rects())).sum()
}

#[test]
fn nothing_is_placed_or_written_again_while_it_scrolls() {
    let mut scene = Scene::new();
    let (across, down) = (signal(0.0), signal(0.0));
    let table = table([10, 20]).position_across(across).position(down);
    mount(&mut scene, table, VIEW[0], VIEW[1], 2.0);
    let layer = scene.hit_test(5.0, 4.0).expect("a line").layer;
    scene[layer].quads.flush_rects(|_, _| {});
    scene[layer].quads.flush_styles(|_, _| {});
    assert!(scrolling::scroll_at(&scene, 25.0, 25.0, 12.0, 9.5));
    assert_eq!(flush::flush(&mut scene, VIEW[0], VIEW[1], 2.0), 0);
    assert_eq!(scene[layer].offset(), [-12.0, -9.5]);
    assert!(!scene[layer].quads.is_dirty());
}

#[test]
fn it_has_an_indicator_for_each_way_and_they_do_not_meet() {
    let (mut app, places) = open(with_thumbs(table([10, 20]), BLUE), [0.0, 0.0]);
    let places_of =
        |app: &Headless| -> Vec<Rect> { thumbs(app.scene()).into_iter().map(place).collect() };
    let ends = |rect: Rect| [rect.x + rect.w, rect.y + rect.h];
    let at_first = places_of(&app);
    let [across, down] = at_first[..] else {
        panic!("two thumbs, not {at_first:?}");
    };
    assert_eq!([across.x, down.y], [2.0, 2.0]);
    assert_eq!([across.h, down.w], [3.0, 3.0]);
    assert_eq!([ends(across)[1], ends(down)[0]], [198.0, 298.0]);
    places[0].set(700.0);
    places[1].set(600.0);
    app.settle();
    let at_last = places_of(&app);
    let [right, foot] = [ends(at_last[0])[0], ends(at_last[1])[1]];
    assert!((right - 293.0).abs() < 1.0, "{right}");
    assert!((foot - 193.0).abs() < 1.0, "{foot}");
}

#[test]
fn an_indicator_alone_goes_as_far_as_the_corner() {
    let end_of = |table: Element| {
        let (app, _) = open(table, [700.0, 600.0]);
        let [thumb] = thumbs(app.scene())[..] else {
            panic!("the other way has none");
        };
        let shown = place(thumb);
        [shown.x + shown.w, shown.y + shown.h]
    };
    let table = || table([10, 20]);
    assert_eq!(end_of(table().scroll_indicator(BLUE)), [298.0, 198.0]);
    assert_eq!(
        end_of(table().scroll_indicator_across(BLUE)),
        [298.0, 198.0]
    );
}

#[test]
fn only_the_indicator_of_the_way_it_went_shows() {
    let mut scene = Scene::new();
    let (across, down) = (signal(0.0), signal(0.0));
    let table = table([10, 20]).position_across(across).position(down);
    let table = with_thumbs(table, BLUE);
    mount(&mut scene, table, VIEW[0], VIEW[1], 1.0);
    testing::fade_thumbs_after(&mut scene, Duration::from_secs(2));
    let shows = |scene: &Scene| -> Vec<bool> {
        let thumbs = thumbs(scene).into_iter();
        thumbs.map(|thumb| thumb.opacity() > 0.0).collect()
    };
    assert_eq!(shows(&scene), [false, false]);
    down.set(40.0);
    flush::flush(&mut scene, VIEW[0], VIEW[1], 1.0);
    assert_eq!(shows(&scene), [false, true]);
    across.set(40.0);
    flush::flush(&mut scene, VIEW[0], VIEW[1], 1.0);
    assert_eq!(shows(&scene), [true, true]);
}

#[test]
fn only_the_texts_near_sight_are_drawn() {
    let (narrow, _) = open(table([12, 14]), [0.0, 0.0]);
    let few = letters(&narrow);
    drop(narrow);
    let (mut wide, places) = open(table([100, 100]), [0.0, 0.0]);
    assert!(letters(&wide) <= few, "{} and {few}", letters(&wide));
    for at in [[5_000.0, 0.0], [5_000.0, 2_000.0], [9_700.0, 3_800.0]] {
        places[0].set(at[0]);
        places[1].set(at[1]);
        wide.settle();
        let first = [at[0] / f64::from(CELL[0]), at[1] / f64::from(CELL[1])];
        let name = format!("{}.{}", first[0] as usize, first[1] as usize);
        assert_eq!(corner(&wide, &name), [0.0, 0.0]);
        let shown = letters(&wide);
        assert!(shown > 60 && shown < 400, "{shown} letters at {at:?}");
    }
}

#[test]
fn a_cell_out_of_sight_is_revealed_both_ways() {
    let (mut app, places) = open(table([10, 20]), [150.0, 110.0]);
    let cut = app.find("4.7").expect("a corner of it is in sight");
    assert_eq!(cut.frame, [250.0, 170.0, 50.0, 30.0]);
    access::perform(cut.id, AccessAction::Reveal);
    app.settle();
    assert_eq!(now(places), [200.0, 128.0]);
    let cut = app.find("2.3").expect("a corner of it is in sight");
    access::perform(cut.id, AccessAction::Reveal);
    app.settle();
    assert_eq!(corner(&app, "2.3"), [0.0, 8.0]);
}

#[test]
fn a_field_that_gets_the_focus_comes_in_sight() {
    let (is_focused, note) = (signal(false), signal(String::new()));
    let field = text_input(note).focused(is_focused).size(120.0, 40.0);
    let line = row()
        .shrink(0.0)
        .child(column().size(900.0, 700.0).shrink(0.0));
    let page = scroll().fill().both_ways();
    let page = page.child(line.child(field.shrink(0.0)));
    let (mut app, places) = open(page, [0.0, 0.0]);
    is_focused.set(true);
    app.settle();
    let [across, down] = now(places);
    assert!(across > 600.0 && down == 0.0, "{across} {down}");
}

#[test]
fn an_element_knows_where_it_is_before_the_next_frame() {
    let marked = element_ref();
    let line = row()
        .shrink(0.0)
        .child(cell(0, 0))
        .child(cell(1, 0).reference(marked));
    let tall = column().size(900.0, 700.0).shrink(0.0);
    let page = scroll().fill().both_ways().child(line).child(tall);
    let (mut app, places) = open(page, [30.0, 5.0]);
    let at = || {
        let frame = marked.node().and_then(Node::frame).expect("it is there");
        [frame.x, frame.y]
    };
    assert_eq!(at(), [70.0, -5.0]);
    places[0].set(90.0);
    places[1].set(25.0);
    assert_eq!(at(), [10.0, -25.0]);
    app.settle();
    assert_eq!(at(), [10.0, -25.0]);
}

fn mounted(element: Element) -> (Headless, Node) {
    let own = element_ref();
    let app = Headless::new(VIEW[0], VIEW[1], 1.0, move || {
        column().fill().child(element.reference(own))
    });
    (app, own.node().expect("it is mounted"))
}

#[test]
fn a_node_says_which_ways_it_scrolls_before_the_next_frame() {
    let small = || scroll().size(200.0, 100.0);
    for (list, across) in [(small(), false), (small().both_ways(), true)] {
        let (_app, list) = mounted(list);
        assert_eq!(list.scrolls(), [false; 2], "there is nothing in it");
        let inside = Node::new(column().size(600.0, 50.0).shrink(0.0));
        list.append(inside);
        assert_eq!(list.scrolls(), [across, false]);
        inside.set_layout(|inside| inside.size(600.0, 500.0).shrink(0.0));
        assert_eq!(list.scrolls(), [across, true]);
        assert_eq!(inside.scrolls(), [false; 2]);
    }
    let wide = column().size(600.0, 500.0).shrink(0.0);
    let (_app, cut) = mounted(column().size(200.0, 100.0).clip().child(wide));
    assert_eq!(cut.scrolls(), [false; 2], "it only clips");
}

#[test]
fn it_may_stop_going_sideways_and_begin_again() {
    let all = element_ref();
    let mut app = Headless::new(VIEW[0], VIEW[1], 1.0, move || {
        column().fill().reference(all)
    });
    let look = |goes_both_ways: bool| -> Element {
        let list = with_thumbs(scroll().size(200.0, 100.0), BLUE);
        if goes_both_ways {
            list.both_ways()
        } else {
            list
        }
    };
    let (list, inside) = (
        Node::new(look(true)),
        Node::new(column().size(600.0, 500.0).shrink(0.0)),
    );
    list.append(inside);
    all.node().expect("it is mounted").append(list);
    app.settle();
    let at = || {
        let frame = inside.frame().expect("it is there");
        [frame.x, frame.y]
    };
    swipe(&mut app, [150.0, 90.0], [-100.0, -80.0]);
    app.settle();
    let [across, down] = at();
    assert!(across < -90.0 && down < -70.0);
    assert_eq!(thumbs(app.scene()).len(), 2);

    list.describe(look(false));
    assert_eq!(at(), [0.0, down]);
    app.settle();
    assert_eq!(at(), [0.0, down]);
    assert_eq!(thumbs(app.scene()).len(), 1);
    swipe(&mut app, [150.0, 90.0], [-100.0, 0.0]);
    app.settle();
    assert_eq!(at(), [0.0, down]);

    list.describe(look(true));
    app.settle();
    assert_eq!(at(), [0.0, down]);
    assert_eq!(thumbs(app.scene()).len(), 2);
    swipe(&mut app, [150.0, 90.0], [-100.0, 0.0]);
    app.settle();
    assert!(at()[0] < -90.0);
}

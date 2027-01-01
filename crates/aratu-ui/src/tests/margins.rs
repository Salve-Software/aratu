use aratu_scene::Scene;

use crate::host::{flush, scrolling};
use crate::{
    Element, Insets, Length, Rgba, Side, Signal, column, horizontal_scroll, list, measured_list,
    mount, row, scroll, show, signal, text,
};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const WINDOW: [f32; 2] = [200.0, 100.0];

fn block(width: f32, height: f32) -> Element {
    row().size(width, height).background(RED)
}

fn boxes(scene: &Scene) -> Vec<[f32; 4]> {
    let mut boxes = Vec::new();
    for id in scene.order() {
        let [x, y] = scene[*id].offset();
        let rects = scene[*id].quads.rects().iter();
        let there = rects.filter(|rect| rect.w > 0.0);
        boxes.extend(there.map(|rect| [rect.x + x, rect.y + y, rect.w, rect.h]));
    }
    boxes
}

fn mounted(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, WINDOW[0], WINDOW[1], 1.0);
    scene
}

fn end_of(root: impl FnOnce(Signal<f64>) -> Element) -> f64 {
    let position = signal(10_000.0);
    let mut scene = mounted(root(position).fill());
    flush::flush(&mut scene, WINDOW[0], WINDOW[1], 1.0);
    position.get()
}

#[test]
fn a_margin_keeps_an_element_apart_from_its_neighbors() {
    let scene = mounted(
        row()
            .fill()
            .child(block(20.0, 10.0))
            .child(block(20.0, 10.0).margin(5.0))
            .child(block(20.0, 10.0).margin_edges(Insets::top(7.0)))
            .child(block(20.0, 10.0).length(Side::MarginLeft, Length::Auto)),
    );
    let corners: Vec<_> = boxes(&scene).iter().map(|[x, y, ..]| [*x, *y]).collect();
    assert_eq!(
        corners,
        [[0.0, 0.0], [25.0, 5.0], [50.0, 7.0], [180.0, 0.0]]
    );
}

#[test]
fn a_margin_that_changes_moves_the_element() {
    let margin = signal(5.0);
    let mut scene = mounted(row().child(block(20.0, 10.0).margin(margin)));
    margin.set(30.0);
    flush::flush(&mut scene, WINDOW[0], WINDOW[1], 1.0);
    assert_eq!(boxes(&scene), [[30.0, 30.0, 20.0, 10.0]]);
}

#[test]
fn an_element_pulled_over_the_one_before_it_covers_its_text() {
    let initials = || text("MM").font_size(30.0);
    let avatar = |color| row().size(50.0, 50.0).background(color);
    let avatars = row()
        .child(avatar(RED).child(initials()))
        .child(avatar(Rgba::WHITE).margin_edges(Insets::left(-40.0)));
    let scene = mounted(avatars);
    let over: Vec<_> = scene.order().iter().map(|id| &scene[*id]).collect();
    assert_eq!(over.len(), 2, "the second is in a layer over the first");
    assert!(over[0].glyphs.hit_test(20.0, 25.0).is_some());
    assert!(over[1].quads.hit_test(20.0, 25.0).is_some());
}

fn covers_the_text(scene: &Scene) -> bool {
    let layers = || scene.order().iter().map(|id| &scene[*id]);
    let text = layers().position(|layer| layer.glyphs.hit_test(20.0, 25.0).is_some());
    let cover = layers().rposition(|layer| layer.quads.hit_test(20.0, 25.0).is_some());
    cover > text
}

fn beside_a_text(pulled: Element) -> Element {
    let words = row().size(50.0, 50.0).child(text("MM").font_size(30.0));
    row().child(words).child(pulled)
}

#[test]
fn a_margin_that_follows_a_closure_pulls_it_over_as_a_fixed_one_does() {
    let card = || block(50.0, 50.0);
    let left = || Insets::left(-40.0);
    let ways: [fn(Element) -> Element; 3] = [
        |card| card.margin_edges(|| Insets::left(-40.0)),
        |card| card.margin(|| -40.0).margin_edges(|| Insets::left(-40.0)),
        |card| card.length(Side::MarginLeft, || Length::Points(-40.0)),
    ];
    assert!(covers_the_text(&mounted(beside_a_text(
        card().margin_edges(left())
    ))));
    for pull in ways {
        assert!(covers_the_text(&mounted(beside_a_text(pull(card())))));
        let shown = show(|| true, move || pull(card()));
        assert!(covers_the_text(&mounted(beside_a_text(shown))));
        let all = row().each(|| vec![0], |it| *it, move |_| pull(card()));
        assert!(covers_the_text(&mounted(beside_a_text(all))));
    }
}

#[test]
fn a_margin_that_follows_a_signal_pulls_it_over_each_time_it_is_less_than_zero() {
    let left = signal(0.0);
    let pulled = block(50.0, 50.0).margin_edges(move || Insets::left(left.get()));
    let mut scene = mounted(beside_a_text(pulled));
    let layers = [(); 3].map(|()| {
        left.set(-40.0);
        flush::flush(&mut scene, WINDOW[0], WINDOW[1], 1.0);
        assert!(covers_the_text(&scene));
        left.set(8.0);
        flush::flush(&mut scene, WINDOW[0], WINDOW[1], 1.0);
        assert_eq!(boxes(&scene), [[58.0, 0.0, 50.0, 50.0]]);
        scene.order().len()
    });
    assert_eq!(layers, [layers[0]; 3], "no turn leaves one more behind");
}

#[test]
fn a_margin_of_more_than_zero_that_follows_a_signal_needs_no_layer() {
    let layers = |card: Element| mounted(beside_a_text(card)).order().len();
    let card = || block(50.0, 50.0);
    assert_eq!(layers(card().margin(|| 8.0)), layers(card()));
}

#[test]
fn a_page_scrolls_until_the_margin_after_its_last_element() {
    let down = |last: Element| {
        end_of(|position| {
            scroll()
                .position(position)
                .child(block(20.0, 150.0))
                .child(last)
        })
    };
    assert_eq!(down(block(20.0, 10.0)), 60.0);
    assert_eq!(down(block(20.0, 10.0).margin(8.0)), 76.0);
    let across = end_of(|position| {
        let card = block(150.0, 20.0).margin(8.0);
        horizontal_scroll()
            .position(position)
            .child(card)
            .child(block(100.0, 20.0))
    });
    assert_eq!(across, 66.0);
}

#[test]
fn a_row_with_a_margin_keeps_to_its_place_in_a_list() {
    let card = |_| row().background(RED).margin(4.0);
    let scene = mounted(list(3, 30.0, card).fill());
    let rows = [4.0, 34.0, 64.0].map(|top| [4.0, top, 192.0, 22.0]);
    assert_eq!(boxes(&scene), rows);
}

#[test]
fn a_list_that_measures_its_rows_counts_their_margins() {
    let card = |_| column().margin(4.0).child(block(20.0, 30.0));
    let mut scene = mounted(measured_list(100, 38.0, card).fill());
    let tops: Vec<_> = boxes(&scene).iter().map(|[_, top, ..]| *top).collect();
    assert_eq!(tops[..3], [4.0, 42.0, 80.0]);
    assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 1e6));
    for _ in 0..3 {
        flush::flush(&mut scene, WINDOW[0], WINDOW[1], 1.0);
    }
    let last = boxes(&scene)
        .iter()
        .map(|[_, top, ..]| *top)
        .fold(0.0, f32::max);
    assert_eq!(last, 66.0, "the last one ends 4 points over the end");
}

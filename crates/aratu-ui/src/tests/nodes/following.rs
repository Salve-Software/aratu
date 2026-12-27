//! Parts of an element held by hand that follow a signal, as an animation goes on.

use std::time::Duration;

use aratu_scene::{Placement, Rect, Scene};

use super::super::shared_elements::boxes;
use super::super::{BLUE, GREEN, RED};
use super::{VIEW, flush};
use crate::host::baking;
use crate::{
    Curve, Element, Node, Pace, Rgba, Signal, Spring, animate, animation, clock, column,
    element_ref, mount, row, signal, text,
};

fn screen() -> (Scene, Node) {
    let mut scene = Scene::new();
    let all = element_ref();
    let root = column().fill().reference(all);
    mount(&mut scene, root, VIEW.0, VIEW.1, 1.0);
    (scene, all.node().expect("it is mounted"))
}

fn card(color: Rgba) -> Element {
    column().size(100.0, 40.0).background(color)
}

fn placement_of(scene: &Scene, color: Rgba) -> Placement {
    let shown = boxes(scene, color);
    assert_eq!(shown.len(), 1, "one shows");
    shown[0].0.placement()
}

fn pass(scene: &mut Scene, seconds: f32) {
    animation::advance(seconds);
    flush(scene);
}

// A frame places what moves on whole pixels, and a track between them.
fn near(one: &Placement, other: &Placement) -> bool {
    let is_near = |a: &[f32], b: &[f32], by: f32| a.iter().zip(b).all(|(a, b)| (a - b).abs() < by);
    let (turned, expected) = (&one.transform, &other.transform);
    is_near(&turned.matrix, &expected.matrix, 0.001)
        && is_near(&turned.translate, &expected.translate, 0.6)
        && is_near(&one.offset, &other.offset, 0.6)
        && is_near(&[one.opacity], &[other.opacity], 0.001)
}

fn all_parts(node: Node, by: Signal<f32>) {
    node.set_offset(move || [60.0 * by.get(), 10.0 * by.get()]);
    node.set_scale(move || 1.0 - 0.5 * by.get());
    node.set_rotation(move || by.get());
    node.set_opacity(move || 1.0 - 0.75 * by.get());
}

#[test]
fn nodes_go_where_frames_would_take_them_while_the_app_sleeps() {
    let timed = Pace::Timed {
        seconds: 0.3,
        curve: Curve::EASE_IN_OUT,
    };
    let eased = Pace::Eased { seconds: 0.3 };
    for pace in [timed, eased, Pace::Spring(Spring::new(3.0, 0.6))] {
        let (mut scene, all) = screen();
        let nodes = [RED, BLUE].map(|color| Node::new(card(color)));
        for node in nodes {
            all.append(node);
        }
        flush(&mut scene);
        let by = signal(0.0);
        for node in nodes {
            all_parts(node, by);
        }
        flush(&mut scene);
        animate(by, 1.0, pace);
        assert!(animation::needs_frames());
        clock::set_override(Some(clock::now()));
        assert!(baking::bake(&mut scene));
        assert!(!animation::needs_frames(), "the compositor plays it");
        let layers = scene.layers().iter().enumerate();
        let tracks = layers.filter_map(|(at, layer)| Some((at, layer.track()?.places().to_vec())));
        let tracks: Vec<(usize, Vec<Placement>)> = tracks.collect();
        assert_eq!(tracks.len(), 2, "one for each node");
        baking::unbake();
        clock::set_override(None);
        flush(&mut scene);
        let steps = tracks[0].1.len();
        assert!(steps > 30, "{steps}");
        for step in 1..steps {
            pass(&mut scene, 1.0 / 120.0);
            for (layer, places) in &tracks {
                let shown = scene.layers()[*layer].placement();
                assert!(
                    near(&shown, &places[step]),
                    "{step}: {shown:?} {:?}",
                    places[step]
                );
            }
        }
        assert_eq!(placement_of(&scene, RED).opacity, 0.25);
    }
}

#[test]
fn a_part_that_is_set_again_leaves_the_others_as_they_go() {
    let (mut scene, all) = screen();
    let node = Node::new(card(RED));
    all.append(node);
    let (by, other) = (signal(0.0), signal(0.0));
    all_parts(node, by);
    flush(&mut scene);
    animate(by, 1.0, (1.0, Curve::LINEAR));
    pass(&mut scene, 0.5);
    let place = placement_of(&scene, RED);
    assert!((place.opacity - 0.625).abs() < 0.001, "{place:?}");

    node.set_opacity(0.9);
    node.set_rotation(move || 2.0 * other.get());
    flush(&mut scene);
    let place = placement_of(&scene, RED);
    assert_eq!(place.opacity, 0.9);
    let scale = |place: &Placement| {
        let [a, b, ..] = place.transform.matrix;
        a.hypot(b)
    };
    assert!((scale(&place) - 0.75).abs() < 0.001, "{place:?}");

    pass(&mut scene, 0.25);
    let place = placement_of(&scene, RED);
    assert_eq!(place.opacity, 0.9, "it does not follow the signal");
    assert!((scale(&place) - 0.625).abs() < 0.001, "and the scale does");
    assert!(place.transform.matrix[1].abs() < 0.001, "it does not turn");
    other.set(0.5);
    flush(&mut scene);
    let turned = placement_of(&scene, RED).transform.matrix[1].abs() / 0.625;
    assert!((turned - 1.0_f32.sin()).abs() < 0.001, "{turned}");
}

#[test]
fn what_it_is_painted_with_follows_a_signal_until_it_is_set_again() {
    let (mut scene, all) = screen();
    let by = signal(0_u8);
    let node = Node::new(card(RED).background(move || Rgba::rgb(by.get(), 1, 1)));
    let draft = Node::new(card(RED).background(move || Rgba::rgb(by.get(), 1, 1)));
    let label = Node::new(text("Aratu").color(move || Rgba::rgb(by.get(), 3, 3)));
    for node in [node, draft, label] {
        all.append(node);
    }
    draft.set_background(BLUE);
    flush(&mut scene);
    let fills = |scene: &Scene| -> Vec<Rgba> {
        let layers = scene.layers().iter();
        let quads = layers.flat_map(|layer| layer.quads.styles().iter().zip(layer.quads.rects()));
        quads
            .filter(|(_, rect)| rect.w > 0.0)
            .map(|(style, _)| style.fill)
            .collect()
    };
    assert_eq!(fills(&scene), [Rgba::rgb(0, 1, 1), BLUE]);

    node.set_background(GREEN);
    by.set(5);
    flush(&mut scene);
    assert_eq!(fills(&scene), [GREEN, BLUE], "what described it has ended");

    node.set_background(move || Rgba::rgb(2, by.get(), 2));
    node.set_radius(move || f32::from(by.get()));
    node.set_border(
        move || f32::from(by.get()) / 5.0,
        move || Rgba::rgb(9, 9, by.get()),
    );
    label.set_color(RED);
    by.set(10);
    flush(&mut scene);
    let style = scene.layers()[0].quads.styles()[0];
    assert_eq!(
        (style.fill, style.border_color),
        (Rgba::rgb(2, 10, 2), Rgba::rgb(9, 9, 10))
    );
    assert_eq!((style.radii().largest(), style.border_width()), (10.0, 2.0));
    let ink = scene.layers()[0].glyphs.styles()[0].color;
    assert_eq!(ink, RED);

    node.describe(card(RED));
    by.set(20);
    flush(&mut scene);
    assert_eq!(
        fills(&scene),
        [RED, BLUE],
        "described again, it follows nothing"
    );
}

#[test]
fn a_node_that_is_not_there_yet_begins_to_follow() {
    let (mut scene, all) = screen();
    let (node, group) = (Node::new(card(RED)), Node::new(row()));
    let by = signal(0.5);
    all_parts(node, by);
    group.append(node);
    flush(&mut scene);
    by.set(1.0);
    all.append(group);
    flush(&mut scene);
    assert_eq!(placement_of(&scene, RED).opacity, 0.25);
    let layers = scene.layers().len();
    by.set(0.0);
    flush(&mut scene);
    assert_eq!(placement_of(&scene, RED).opacity, 1.0);
    animate(by, 1.0, Spring::default());
    assert!(baking::bake(&mut scene) && !animation::needs_frames());
    assert_eq!(scene.layers().len(), layers);

    node.remove();
    flush(&mut scene);
    assert!(boxes(&scene, RED).is_empty());
    by.set(0.3);
    assert_eq!(by.readers().unwrap_or_default().len(), 0, "nobody follows");
}

fn take_changes(scene: &mut Scene) -> Vec<u32> {
    let order = scene.order().to_vec();
    let changes = order.into_iter().map(|id| {
        let layer = &mut scene[id];
        layer.quads.take_changes() + layer.glyphs.take_changes() + layer.pictures.take_changes()
    });
    changes.collect()
}

fn list_of_rows(all: Node, count: usize) -> Vec<Node> {
    let rows = (0..count).map(|at| {
        let mark = column().size(20.0, 20.0).background(BLUE);
        let row = row().gap(8.0).padding(8.0).background(GREEN).child(mark);
        Node::new(row.child(text(format!("Row {at}"))))
    });
    let rows: Vec<Node> = rows.collect();
    for row in &rows {
        all.append(*row);
    }
    rows
}

#[test]
fn a_row_that_shrinks_as_it_is_pressed_costs_what_is_in_it() {
    let (mut scene, all) = screen();
    let rows = list_of_rows(all, 40);
    flush(&mut scene);
    let layers = scene.order().len();
    take_changes(&mut scene);
    let letters_and_boxes = "Row7".len() as u32 + 2;

    let pressed = signal(0.0);
    rows[7].set_scale(move || 1.0 - 0.05 * pressed.get());
    let press = animate(pressed, 1.0, (0.08, Curve::EASE_OUT));
    let placed = flush(&mut scene);
    let changes = take_changes(&mut scene);
    assert!(baking::bake(&mut scene) && !animation::needs_frames());
    assert_eq!(scene.order().len(), layers + 1, "one layer more");
    let (own, others) = changes.split_last().expect("the last is its own");
    let left: u32 = others.iter().sum();
    assert_eq!(left, letters_and_boxes, "what left the layer of the list");
    assert!(
        *own <= 4 * letters_and_boxes,
        "{own}: written, placed and styled"
    );
    assert_eq!(placed, 3, "only what is in it is placed");

    assert!(press.is_running());
    let released = signal(0.0);
    rows[7].set_scale(move || 0.95 + 0.05 * released.get());
    animate(released, 1.0, Spring::new(4.0, 0.5));
    assert_eq!(flush(&mut scene), 0, "no element is placed again");
    assert!(baking::bake(&mut scene) && !animation::needs_frames());
    assert_eq!(scene.order().len(), layers + 1);
    assert_eq!(take_changes(&mut scene).iter().sum::<u32>(), 0);

    rows[7].set_scale(1.0);
    assert_eq!(flush(&mut scene), 0);
    assert_eq!(
        scene.order().len(),
        layers + 1,
        "the layer stays for the next time"
    );
    assert_eq!(take_changes(&mut scene).iter().sum::<u32>(), 0);
}

#[test]
fn a_node_says_where_it_is_on_its_way() {
    let (mut scene, all) = screen();
    let (outer, node) = (Node::new(card(BLUE)), Node::new(card(RED)));
    all.append(outer);
    outer.append(node);
    let by = signal(0.0);
    outer.set_offset(move || [200.0 * by.get(), 0.0]);
    node.set_offset(move || [0.0, 100.0 * by.get()]);
    flush(&mut scene);
    let start = clock::now();
    clock::set_override(Some(start));
    let run = animate(by, 1.0, (2.0, Curve::LINEAR));
    assert!(baking::bake(&mut scene));
    for part in [0.25_f32, 0.5] {
        clock::set_override(Some(start + Duration::from_secs_f32(2.0 * part)));
        let place = node.frame().expect("it is there");
        let (x, y) = (200.0 * part, 100.0 * part);
        assert!(
            (place.x - x).abs() < 0.01 && (place.y - y).abs() < 0.01,
            "{place:?}"
        );
        assert!(!animation::needs_frames(), "to ask does not stop it");
    }
    run.stop();
    assert_eq!(by.get(), 0.5, "where it was seen");
    clock::set_override(None);
    flush(&mut scene);
    assert_eq!(
        node.frame().map(|place| [place.x, place.y]),
        Some([100.0, 50.0])
    );
}

#[test]
fn one_described_again_on_its_way_is_not_taken_back_to_it() {
    let (mut scene, all) = screen();
    let node = Node::new(card(RED));
    all.append(node);
    let by = signal(0.0);
    all_parts(node, by);
    flush(&mut scene);
    animate(by, 1.0, (1.0, Curve::LINEAR));
    pass(&mut scene, 0.5);
    assert!(baking::bake(&mut scene));
    node.describe(card(RED));
    assert_eq!(node.frame(), Some(Rect::new(0.0, 0.0, 100.0, 40.0)));
    pass(&mut scene, 1.0);
    let place = placement_of(&scene, RED);
    assert_eq!((place.offset, place.opacity), ([0.0, 0.0], 1.0));
}

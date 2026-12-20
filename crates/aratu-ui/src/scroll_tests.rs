use aratu_scene::{Rect, Scene};

use crate::{Element, Rgba, Signal, horizontal_scroll, host, mount, row, scroll, signal};

fn strip(position: Signal<f64>) -> Element {
    horizontal_scroll()
        .position(position)
        .child(row().width(60.0).background(Rgba::BLACK))
        .child(row().width(80.0).background(Rgba::WHITE))
        .child(row().width(120.0).background(Rgba::BLACK))
}

fn nested(x: Signal<f64>, y: Signal<f64>) -> Element {
    scroll()
        .position(y)
        .fill()
        .child(strip(x).height(70.0).shrink(0.0))
        .child(row().height(400.0).background(Rgba::WHITE))
}

#[test]
fn horizontal_scrolling_only_changes_the_layer_offset() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    mount(&mut scene, strip(position).fill(), 100.0, 80.0, 1.0);
    let layer = scene.hit_test(5.0, 4.0).unwrap().layer;
    scene[layer].quads.flush_rects(|_, _| {});
    scene[layer].quads.flush_styles(|_, _| {});
    assert!(host::scroll_at(25.0, 25.0, 65.0, 2.0));
    assert_eq!(host::flush(&mut scene, 100.0, 80.0, 1.0), 0);
    assert_eq!(position.get(), 65.0);
    assert_eq!(scene[layer].offset(), [-65.0, 0.0]);
    assert!(!scene[layer].quads.is_dirty());
    let hit = scene.hit_test(5.0, 4.0).unwrap();
    assert_eq!(
        scene[layer].quads.style(hit.quad).unwrap().fill,
        Rgba::WHITE
    );
    assert!(scene.hit_test(110.0, 4.0).is_none());
    assert!(!host::scroll_at(110.0, 4.0, 10.0, 0.0));
}

#[test]
fn horizontal_extent_includes_both_padding_edges() {
    let mut scene = Scene::new();
    let position = signal(500.0);
    mount(
        &mut scene,
        strip(position).padding(10.0).gap(5.0).fill(),
        100.0,
        80.0,
        1.0,
    );
    assert_eq!(position.get(), 190.0);
    host::flush(&mut scene, 160.0, 80.0, 1.0);
    assert_eq!(position.get(), 130.0);
    position.set(-40.0);
    host::flush(&mut scene, 160.0, 80.0, 1.0);
    assert_eq!(position.get(), 0.0);
}

#[test]
fn wheel_input_uses_the_matching_ancestor_and_intersects_clips() {
    let mut scene = Scene::new();
    let (x, y) = (signal(0.0), signal(0.0));
    mount(&mut scene, nested(x, y), 100.0, 100.0, 1.0);
    assert!(host::scroll_at(20.0, 20.0, 30.0, 1.0));
    assert!(host::scroll_at(20.0, 20.0, 1.0, 25.0));
    host::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!((x.get(), y.get()), (30.0, 25.0));
    let layer = scene.hit_test(10.0, 10.0).unwrap().layer;
    assert_eq!(scene[layer].offset(), [-30.0, -25.0]);
    assert_eq!(scene[layer].clip(), Some(Rect::new(0.0, 0.0, 100.0, 45.0)));
    assert!(!host::scroll_at(10.0, 50.0, 50.0, 0.0));
}

#[test]
fn a_drag_keeps_its_axis_when_the_finger_changes_direction() {
    let mut scene = Scene::new();
    let (x, y) = (signal(0.0), signal(0.0));
    mount(&mut scene, nested(x, y), 100.0, 100.0, 1.0);
    assert!(!host::drag_begin(90.0, 60.0, 0.0));
    assert!(!host::drag_move(89.0, 58.0, 0.01));
    assert!(host::drag_move(70.0, 59.0, 0.02));
    assert!(host::drag_move(50.0, 5.0, 0.04));
    host::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!((x.get(), y.get()), (20.0, 0.0));
    assert!(host::drag_end(0.05));
    assert!(host::coast(0.01));
    host::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(x.get() > 20.0);
    assert_eq!(y.get(), 0.0);
    assert!(host::drag_begin(90.0, 60.0, 1.0));
    assert!(!host::coast(0.01));
    assert!(host::drag_move(89.0, 40.0, 1.02));
    assert!(host::drag_move(89.0, 20.0, 1.04));
    host::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(y.get(), 20.0);
}

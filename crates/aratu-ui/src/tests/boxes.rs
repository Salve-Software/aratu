use aratu_scene::{Rect, Scene};

use super::dynamic::framed;
use super::{BLUE, GREEN, RED, quad_at, settle};
use crate::host::{environment, flush, mounting};
use crate::{Gradient, Insets, column, row, safe_area, signal};

#[test]
fn an_offset_moves_a_subtree_without_placing_a_node() {
    let mut scene = Scene::new();
    let by = signal([0.0_f32, 0.0]);
    let card = column()
        .size(40.0, 40.0)
        .background(RED)
        .offset(move || by.get())
        .child(row().size(10.0, 10.0).background(GREEN));
    mounting::mount(&mut scene, framed(card));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(
        quad_at(&scene, 5.0, 25.0).1.fill,
        GREEN,
        "the child, at the card's corner"
    );
    settle(&mut scene);

    by.set([30.0, 12.0]);
    assert_eq!(
        flush::flush(&mut scene, 100.0, 100.0, 1.0),
        0,
        "no node was placed"
    );
    assert_eq!(scene.hit_test(5.0, 25.0), None, "the card left");
    assert_eq!(quad_at(&scene, 35.0, 37.0).1.fill, GREEN, "with its child");
    assert_eq!(quad_at(&scene, 60.0, 50.0).1.fill, RED);
    assert_eq!(
        quad_at(&scene, 50.0, 65.0).1.fill,
        GREEN,
        "the footer after it paints above where they overlap"
    );
}

#[test]
fn an_opacity_fades_the_layers_of_a_subtree_and_of_what_is_in_it() {
    let mut scene = Scene::new();
    let shown = signal(1.0_f32);
    let card = column()
        .size(40.0, 40.0)
        .background(RED)
        .opacity(move || shown.get())
        .child(row().size(10.0, 10.0).background(GREEN).opacity(0.5));
    mounting::mount(&mut scene, framed(card));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let fade = |scene: &Scene, x: f32, y: f32| {
        let layer = scene.hit_test(x, y).unwrap().layer;
        scene[layer].opacity()
    };
    assert_eq!(fade(&scene, 30.0, 50.0), 1.0);
    assert_eq!(fade(&scene, 5.0, 25.0), 0.5, "the child has its own");
    settle(&mut scene);

    shown.set(0.5);
    assert_eq!(
        flush::flush(&mut scene, 100.0, 100.0, 1.0),
        0,
        "no node was placed"
    );
    assert_eq!(fade(&scene, 30.0, 50.0), 0.5);
    assert_eq!(
        fade(&scene, 5.0, 25.0),
        0.25,
        "and fades with the card it is in"
    );
    assert_eq!(fade(&scene, 50.0, 10.0), 1.0, "the header is not in it");
}

#[test]
fn children_are_laid_out_inside_their_parent() {
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .padding(10.0)
        .gap(5.0)
        .child(row().height(20.0).background(RED))
        .child(row().height(30.0).background(GREEN));

    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 200.0, 1.0);

    assert_eq!(
        quad_at(&scene, 15.0, 15.0).0,
        Rect::new(10.0, 10.0, 80.0, 20.0)
    );
    assert_eq!(
        quad_at(&scene, 15.0, 40.0).0,
        Rect::new(10.0, 35.0, 80.0, 30.0)
    );
    assert_eq!(scene.hit_test(15.0, 32.0), None, "the gap is empty");
}

#[test]
fn each_side_can_have_its_own_padding() {
    let mut scene = Scene::new();
    let insets = Insets {
        top: 10.0,
        right: 20.0,
        bottom: 30.0,
        left: 40.0,
    };
    let root = column()
        .fill()
        .padding_edges(insets)
        .child(row().grow(1.0).background(RED));

    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 200.0, 1.0);

    assert_eq!(
        quad_at(&scene, 50.0, 50.0).0,
        Rect::new(40.0, 10.0, 40.0, 160.0)
    );
}

#[test]
fn padding_bound_to_the_safe_area_follows_the_view() {
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .padding_edges(safe_area)
        .child(row().grow(1.0).background(RED));
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 200.0, 1.0);
    assert_eq!(
        quad_at(&scene, 50.0, 100.0).0,
        Rect::new(0.0, 0.0, 100.0, 200.0)
    );

    environment::set_safe_area(Insets {
        top: 50.0,
        bottom: 30.0,
        ..Insets::default()
    });
    flush::flush(&mut scene, 100.0, 200.0, 1.0);

    assert_eq!(
        quad_at(&scene, 50.0, 100.0).0,
        Rect::new(0.0, 50.0, 100.0, 120.0)
    );
}

#[test]
fn resizing_the_view_moves_only_what_layout_moves() {
    let mut scene = Scene::new();
    let root = row()
        .fill()
        .child(row().width(40.0).background(RED))
        .child(row().grow(1.0).background(GREEN));
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 50.0, 1.0);
    assert_eq!(
        quad_at(&scene, 50.0, 10.0).0,
        Rect::new(40.0, 0.0, 60.0, 50.0)
    );
    settle(&mut scene);

    flush::flush(&mut scene, 100.0, 50.0, 1.0);
    assert!(!scene.is_dirty(), "same size, nothing to do");

    flush::flush(&mut scene, 140.0, 50.0, 1.0);
    assert_eq!(
        quad_at(&scene, 50.0, 10.0).0,
        Rect::new(40.0, 0.0, 100.0, 50.0)
    );
    assert_eq!(
        quad_at(&scene, 10.0, 10.0).0,
        Rect::new(0.0, 0.0, 40.0, 50.0)
    );
}

#[test]
fn a_reactive_width_lays_out_again_and_moves_what_follows() {
    let width = signal(20.0_f32);
    let mut scene = Scene::new();
    let root = row()
        .fill()
        .child(
            row()
                .width(move || width.get())
                .height(10.0)
                .background(RED),
        )
        .child(row().size(10.0, 10.0).background(GREEN))
        .child(column().child(row().size(10.0, 10.0).background(BLUE)));
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(quad_at(&scene, 5.0, 5.0).0, Rect::new(0.0, 0.0, 20.0, 10.0));
    assert_eq!(
        quad_at(&scene, 25.0, 5.0).0,
        Rect::new(20.0, 0.0, 10.0, 10.0)
    );

    width.set(50.0);
    let placed = flush::flush(&mut scene, 100.0, 100.0, 1.0);

    assert_eq!(quad_at(&scene, 5.0, 5.0).0, Rect::new(0.0, 0.0, 50.0, 10.0));
    assert_eq!(
        quad_at(&scene, 55.0, 5.0).0,
        Rect::new(50.0, 0.0, 10.0, 10.0)
    );
    assert_eq!(
        quad_at(&scene, 65.0, 5.0).0,
        Rect::new(60.0, 0.0, 10.0, 10.0),
        "a grandchild moves with its parent"
    );
    assert_eq!(placed, 5, "every node moved or is on the path");

    width.set(50.0);
    assert_eq!(flush::flush(&mut scene, 100.0, 100.0, 1.0), 0);
}

#[test]
fn a_sized_element_keeps_its_size_when_its_siblings_overflow() {
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .child(row().height(10.0).background(RED))
        .child(row().height(300.0).background(GREEN))
        .child(row().height(40.0).shrink(1.0).background(BLUE));

    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 200.0, 1.0);

    assert_eq!(
        quad_at(&scene, 5.0, 5.0).0,
        Rect::new(0.0, 0.0, 100.0, 10.0)
    );
    assert_eq!(
        quad_at(&scene, 5.0, 150.0).0,
        Rect::new(0.0, 10.0, 100.0, 300.0)
    );
    assert_eq!(
        scene.hit_test(5.0, 315.0),
        None,
        "only what asked to shrink did"
    );
}

#[test]
fn grow_and_padding_follow_their_signals() {
    let share = signal(1.0_f32);
    let inset = signal(0.0_f32);
    let mut scene = Scene::new();
    let root = row()
        .fill()
        .padding(move || inset.get())
        .child(row().grow(move || share.get()).background(RED))
        .child(row().grow(1.0).background(GREEN));
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 40.0, 1.0);
    assert_eq!(quad_at(&scene, 5.0, 5.0).0, Rect::new(0.0, 0.0, 50.0, 40.0));

    share.set(3.0);
    flush::flush(&mut scene, 100.0, 40.0, 1.0);
    assert_eq!(quad_at(&scene, 5.0, 5.0).0, Rect::new(0.0, 0.0, 75.0, 40.0));

    inset.set(10.0);
    flush::flush(&mut scene, 100.0, 40.0, 1.0);
    assert_eq!(
        quad_at(&scene, 15.0, 15.0).0,
        Rect::new(10.0, 10.0, 60.0, 20.0)
    );
}

#[test]
fn edges_land_on_device_pixels() {
    let mut scene = Scene::new();
    let root = row()
        .fill()
        .padding(0.3)
        .child(row().size(10.0, 10.0).background(RED));
    mounting::mount(&mut scene, root);

    flush::flush(&mut scene, 100.0, 100.0, 2.0);
    assert_eq!(
        quad_at(&scene, 5.0, 5.0).0,
        Rect::new(0.5, 0.5, 10.0, 10.0),
        "half a point is one pixel at 2x"
    );

    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(
        quad_at(&scene, 5.0, 5.0).0,
        Rect::new(1.0, 1.0, 10.0, 10.0),
        "no length is rounded to nothing"
    );
}

#[test]
fn a_reactive_background_restyles_its_quad_when_the_signal_changes() {
    let on = signal(false);
    let mut scene = Scene::new();
    let root = row()
        .fill()
        .child(
            row()
                .size(10.0, 10.0)
                .background(move || if on.get() { GREEN } else { RED }),
        )
        .child(row().size(10.0, 10.0).background(BLUE));
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(quad_at(&scene, 5.0, 5.0).1.fill, RED);
    settle(&mut scene);

    on.set(true);
    assert!(!scene.is_dirty(), "the scene changes at flush, not at set");
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    assert_eq!(quad_at(&scene, 5.0, 5.0).1.fill, GREEN);
    assert_eq!(quad_at(&scene, 15.0, 5.0).1.fill, BLUE);
    let mut rects_touched = 0;
    scene.layers_mut()[0]
        .quads
        .flush_rects(|_, _| rects_touched += 1);
    assert_eq!(rects_touched, 0, "a color change moves nothing");
}

#[test]
fn a_border_with_no_width_leaves_a_gradient_as_it_is() {
    let mut scene = Scene::new();
    let color = signal(BLUE);
    let gradient = Gradient {
        from: RED,
        to: GREEN,
        radians: 0.0,
    };
    let band = row().size(24.0, 24.0).gradient(gradient);
    let band = band.border(0.0, move || color.get());
    mounting::mount(&mut scene, column().child(band));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let (_, before) = quad_at(&scene, 1.0, 12.0);
    color.set(RED);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(quad_at(&scene, 1.0, 12.0).1, before);
}

#[test]
fn a_border_is_drawn_without_a_background() {
    let mut scene = Scene::new();
    let ring = row().size(24.0, 24.0).radius(12.0).border(2.0, GREEN);
    mounting::mount(&mut scene, column().child(ring));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let (rect, style) = quad_at(&scene, 1.0, 12.0);
    assert_eq!((rect.w, style.border_width()), (24.0, 2.0));
    assert_eq!(style.border_color, GREEN);
}

use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::{Rect, Scene};

use crate::host::{placing, scrolling};
use crate::{
    Element, Rgba, Signal, column, list, measured_list, mount, row, signal, text, variable_list,
};

const EVEN: Rgba = Rgba::rgb(255, 0, 0);
const ODD: Rgba = Rgba::rgb(0, 255, 0);

fn stripe(index: Signal<usize>) -> Element {
    row().background(move || {
        if index.get().is_multiple_of(2) {
            EVEN
        } else {
            ODD
        }
    })
}

fn at(scene: &Scene, y: f32) -> (Rect, Rgba) {
    let hit = scene.hit_test(50.0, y).expect("a row under the point");
    let layer = &scene[hit.layer];
    let rect = layer.quads.rect(hit.quad).unwrap();
    (
        rect.at(rect.x, rect.y + layer.offset()[1]),
        layer.quads.style(hit.quad).unwrap().fill,
    )
}

#[test]
fn unequal_rows_leave_the_gap_out_of_hit_testing() {
    let root = variable_list(vec![20.0, 45.0, 30.0], stripe)
        .gap(5.0)
        .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    assert_eq!(at(&scene, 10.0), (Rect::new(0.0, 0.0, 100.0, 20.0), EVEN));
    assert!(scene.hit_test(50.0, 22.0).is_none());
    assert_eq!(at(&scene, 60.0), (Rect::new(0.0, 25.0, 100.0, 45.0), ODD));
    assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 500.0));
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(at(&scene, 99.0), (Rect::new(0.0, 70.0, 100.0, 30.0), EVEN));
}

#[test]
fn changing_heights_with_the_same_sum_keeps_the_mounted_rows() {
    let heights = signal(vec![20.0, 60.0, 20.0]);
    let builds = Rc::new(Cell::new(0));
    let built = Rc::clone(&builds);
    let root = variable_list(
        move || heights.get(),
        move |index| {
            built.set(built.get() + 1);
            stripe(index)
        },
    )
    .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    assert_eq!(at(&scene, 40.0).1, ODD);
    heights.set(vec![60.0, 20.0, 20.0]);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(at(&scene, 40.0).1, EVEN);
    assert_eq!(at(&scene, 62.0).0, Rect::new(0.0, 60.0, 100.0, 20.0));
    assert_eq!(builds.get(), 3);
    heights.set(vec![]);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(scene.hit_test(50.0, 10.0).is_none());
    heights.set(vec![17.0]);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(at(&scene, 5.0).0.h, 17.0);
    assert!(scene.hit_test(50.0, 18.0).is_none());
}

#[test]
fn a_distant_jump_reuses_rows_at_their_new_heights() {
    let position = signal(0.0);
    let heights = (0..100_000)
        .map(|i| if i % 2 == 0 { 20.0 } else { 40.0 })
        .collect::<Vec<_>>();
    let mut scene = Scene::new();
    let root = variable_list(heights, stripe).position(position).fill();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    for target in [1_500_020.0, 60.0, 120_020.0] {
        position.set(target);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        let (rect, color) = at(&scene, 1.0);
        assert_eq!(rect.y, 0.0);
        assert_eq!(
            (rect.h, color),
            if target == 60.0 {
                (20.0, EVEN)
            } else {
                (40.0, ODD)
            }
        );
        assert!(scene.layers()[1].quads.len() <= 8);
    }
}

#[test]
fn a_reactive_gap_updates_offsets_and_scroll_extent() {
    let gap = signal(0.0);
    let position = signal(0.0);
    let mut scene = Scene::new();
    let root = list(4, 25.0, stripe)
        .gap(move || gap.get())
        .position(position)
        .fill();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    gap.set(10.0);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(scene.hit_test(50.0, 30.0).is_none());
    position.set(500.0);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 30.0);
    gap.set(0.0);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 0.0);
}

#[test]
fn measuring_a_row_above_the_view_keeps_the_anchor_at_the_same_pixel() {
    let extra = signal(0.0);
    let position = signal(0.0);
    let root = measured_list(200, 30.0, move |index| {
        stripe(index).child(row().height(move || {
            if index.get() == 99 {
                30.0 + extra.get()
            } else {
                30.0
            }
        }))
    })
    .gap(3.0)
    .position(position)
    .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    position.set(3305.0);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    let anchor = at(&scene, 5.0);
    assert_eq!(anchor, (Rect::new(0.0, -5.0, 100.0, 30.0), EVEN));

    extra.set(35.0);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 3340.0);
    assert_eq!(at(&scene, 5.0), anchor);
}

#[test]
fn measuring_after_a_distant_jump_reuses_the_mounted_rows() {
    let position = signal(0.0);
    let builds = Rc::new(Cell::new(0));
    let built = Rc::clone(&builds);
    let root = measured_list(100_000, 30.0, move |index| {
        built.set(built.get() + 1);
        stripe(index).height(move || if index.get() == 50_000 { 45.0 } else { 30.0 })
    })
    .position(position)
    .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    for (target, height) in [(1_500_003.0, 45.0), (63.0, 30.0), (1_500_003.0, 45.0)] {
        position.set(target);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        assert_eq!(at(&scene, 1.0), (Rect::new(0.0, -3.0, 100.0, height), EVEN));
    }
    assert!(builds.get() <= 10);
}

#[test]
fn a_measured_row_can_wrap_its_text_when_the_view_resizes() {
    let root = measured_list(100, 40.0, |_| {
        column()
            .fill()
            .background(EVEN)
            .child(text("A row whose content wraps across several lines."))
    })
    .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 400.0, 300.0, 1.0);
    let wide = at(&scene, 1.0).0.h;
    assert!(wide > 1.0 && wide < 40.0);

    placing::flush(&mut scene, 100.0, 300.0, 1.0);
    let narrow = at(&scene, 1.0).0.h;
    assert!(narrow > wide, "row heights were {wide} and {narrow}");
    assert_eq!(at(&scene, narrow + 1.0).0.y, narrow);
}

#[test]
fn shrinking_the_measured_tail_clamps_and_publishes_the_position() {
    let position = signal(500.0);
    let count = signal(20);
    let root = measured_list(
        move || count.get(),
        30.0,
        |index| stripe(index).height(30.0),
    )
    .position(position)
    .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 500.0);

    count.set(7);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 110.0);
    assert_eq!(at(&scene, 99.0).0, Rect::new(0.0, 70.0, 100.0, 30.0));
}

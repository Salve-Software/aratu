use crate::host::testing;
use std::f32::consts::FRAC_PI_2;

use aratu_scene::{Scene, Transform};

use crate::host::{access, flush};
use crate::{Rgba, column, mount, row, scroll, signal, text};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const GREEN: Rgba = Rgba::rgb(0, 255, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

fn fill_at(scene: &Scene, x: f32, y: f32) -> Option<Rgba> {
    let hit = scene.hit_test(x, y)?;
    scene[hit.layer]
        .quads
        .style(hit.quad)
        .map(|style| style.fill)
}

#[test]
fn a_scaled_element_grows_about_its_center() {
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .padding(20.0)
        .child(row().size(40.0, 40.0).background(RED).scale(2.0));
    mount(&mut scene, root, 200.0, 200.0, 1.0);

    assert_eq!(fill_at(&scene, 1.0, 1.0), Some(RED));
    assert_eq!(fill_at(&scene, 79.0, 79.0), Some(RED));
    assert_eq!(fill_at(&scene, 81.0, 40.0), None);
}

#[test]
fn changing_the_scale_lays_out_and_moves_no_quad() {
    let mut scene = Scene::new();
    let by = signal(1.0_f32);
    let root = column().fill().child(
        row()
            .size(50.0, 50.0)
            .background(RED)
            .scale(move || by.get()),
    );
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    let layer = scene.hit_test(25.0, 25.0).expect("the element").layer;
    scene[layer].quads.flush_rects(|_, _| {});
    scene[layer].quads.flush_styles(|_, _| {});

    by.set(2.0);

    assert_eq!(flush::flush(&mut scene, 200.0, 200.0, 1.0), 0);
    assert!(!scene[layer].quads.is_dirty());
    assert_eq!(
        scene[layer].transform(),
        Transform::around([25.0, 25.0], 2.0, 0.0)
    );
    assert_eq!(fill_at(&scene, 70.0, 70.0), Some(RED));
}

#[test]
fn a_turned_element_is_hit_where_it_shows() {
    let mut scene = Scene::new();
    let bar = row().size(100.0, 10.0).background(RED).rotation(FRAC_PI_2);
    mount(
        &mut scene,
        column().fill().padding(50.0).child(bar),
        200.0,
        200.0,
        1.0,
    );

    assert_eq!(fill_at(&scene, 100.0, 10.0), Some(RED), "now upright");
    assert_eq!(fill_at(&scene, 100.0, 100.0), Some(RED));
    assert_eq!(fill_at(&scene, 60.0, 55.0), None, "where its left end was");
}

#[test]
fn a_moved_element_inside_a_scaled_one_scales_with_it() {
    let mut scene = Scene::new();
    let card = column()
        .size(100.0, 100.0)
        .background(GREEN)
        .scale(2.0)
        .child(row().size(10.0, 10.0).background(BLUE).offset([20.0, 0.0]));
    mount(
        &mut scene,
        column().fill().padding(50.0).child(card),
        300.0,
        300.0,
        1.0,
    );

    assert_eq!(fill_at(&scene, 41.0, 1.0), Some(BLUE));
    assert_eq!(fill_at(&scene, 59.0, 19.0), Some(BLUE));
    assert_eq!(fill_at(&scene, 65.0, 10.0), Some(GREEN));
    assert_eq!(fill_at(&scene, 199.0, 199.0), Some(GREEN));
}

#[test]
fn a_turned_element_turns_about_where_layout_puts_it() {
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .center()
        .child(row().size(40.0, 40.0).background(RED).rotation(0.5));
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    let layer = scene.hit_test(100.0, 100.0).expect("the element").layer;
    assert_eq!(
        scene[layer].transform(),
        Transform::around([100.0, 100.0], 1.0, 0.5)
    );

    flush::flush(&mut scene, 300.0, 300.0, 1.0);

    assert_eq!(
        scene[layer].transform(),
        Transform::around([150.0, 150.0], 1.0, 0.5)
    );
}

#[test]
fn a_finger_scrolls_a_scaled_scroll_element_by_what_it_covers() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let card = column().size(100.0, 100.0).scale(2.0).child(
        scroll()
            .fill()
            .position(position)
            .child(row().size(100.0, 400.0).background(RED)),
    );
    mount(&mut scene, column().fill().child(card), 200.0, 200.0, 1.0);

    assert!(!testing::drag_begin(&scene, 100.0, 140.0, 0.0));
    assert!(testing::drag_move(100.0, 120.0, 0.02));
    assert!(testing::drag_move(100.0, 80.0, 0.04));
    flush::flush(&mut scene, 200.0, 200.0, 1.0);

    assert_eq!(position.get(), 20.0, "half the finger's travel");
}

#[test]
fn a_scroll_element_inside_a_scaled_one_cuts_to_where_it_shows() {
    let mut scene = Scene::new();
    let card = column().size(100.0, 100.0).scale(0.5).child(
        scroll()
            .fill()
            .child(row().size(100.0, 400.0).background(RED)),
    );
    mount(&mut scene, column().fill().child(card), 200.0, 200.0, 1.0);

    let layer = scene.hit_test(50.0, 50.0).expect("the content").layer;
    assert_eq!(
        scene[layer].placement().clip_rect(),
        Some(aratu_scene::Rect::new(25.0, 25.0, 50.0, 50.0))
    );
    assert_eq!(fill_at(&scene, 50.0, 80.0), None, "cut below the box");
}

#[test]
fn assistive_technologies_see_the_scaled_box() {
    let mut scene = Scene::new();
    let button = row()
        .size(40.0, 20.0)
        .scale(2.0)
        .on_tap(|| {})
        .child(text("Go"));
    mount(
        &mut scene,
        column().fill().padding(50.0).child(button),
        300.0,
        300.0,
        1.0,
    );
    flush::flush(&mut scene, 300.0, 300.0, 1.0);

    let access = access::elements();
    let go = access
        .iter()
        .find(|access| access.label == "Go")
        .expect("the button");
    assert_eq!(go.frame, [30.0, 40.0, 80.0, 40.0]);
}

#[test]
#[ignore = "reports timings of turning every element each frame"]
fn measure_spinning_elements() {
    let hot = spin_frames(std::time::Duration::ZERO);
    let idle = spin_frames(std::time::Duration::from_millis(7));
    println!(
        "\n{{\"hot_effects_us\":{:.1},\"hot_flush_us\":{:.1},\"idle_effects_us\":{:.1},\"idle_flush_us\":{:.1}}}",
        hot.0, hot.1, idle.0, idle.1
    );
}

fn spin_frames(rest: std::time::Duration) -> (f64, f64) {
    let mut scene = Scene::new();
    let clock = signal(0.0_f32);
    let tiles = (0..1800).map(|index| {
        let phase = index as f32;
        row()
            .size(44.0, 44.0)
            .background(RED)
            .rotation(move || clock.get() * 1.5 + phase * 0.07)
            .scale(move || 0.85 + 0.15 * (clock.get() * 2.0 + phase * 0.13).sin())
    });
    mount(
        &mut scene,
        row().wrap().gap(8.0).children(tiles),
        432.0,
        900.0,
        2.0,
    );
    let (mut effects, mut placing) = (Vec::new(), Vec::new());
    for frame in 0..400 {
        let start = std::time::Instant::now();
        clock.set(frame as f32 / 120.0);
        let set = start.elapsed();
        flush::flush(&mut scene, 432.0, 900.0, 2.0);
        effects.push(set.as_secs_f64() * 1e6);
        placing.push(start.elapsed().checked_sub(set).unwrap().as_secs_f64() * 1e6);
        std::thread::sleep(rest);
    }
    let median = |values: &mut Vec<f64>| {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    (median(&mut effects), median(&mut placing))
}

#[test]
fn what_is_in_a_turned_element_shows_wherever_that_is() {
    let glyphs = |height: f32, is_absolute: bool| {
        let mark = if is_absolute {
            column().absolute().top(60.0).child(text("mark"))
        } else {
            let above = row().height(60.0).shrink(0.0);
            column().child(above).child(text("mark")).shrink(0.0)
        };
        let turned = column().size(40.0, height).rotation(0.1).child(mark);
        let page = scroll().fill().child(turned.offset([0.0, -40.0]));
        let page = page.child(row().height(400.0));
        let at = signal(0.0_f64);
        let mut scene = Scene::new();
        mount(&mut scene, page.position(at), 200.0, 40.0, 1.0);
        at.set(30.0);
        flush::flush(&mut scene, 200.0, 40.0, 1.0);
        let layers = scene.order().iter();
        layers
            .map(|layer| scene[*layer].glyphs.len())
            .sum::<usize>()
    };
    let every = [(0.0, true), (8.0, true), (0.0, false), (8.0, false)];
    assert_eq!(
        every.map(|(height, is_absolute)| glyphs(height, is_absolute)),
        [4; 4]
    );
}

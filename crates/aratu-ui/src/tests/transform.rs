use crate::host::testing;
use std::f32::consts::FRAC_PI_2;

use aratu_scene::{Rect, Scene, Transform};

use crate::host::{access, flush};
use crate::{
    Curve, Headless, Node, Rgba, Spring, Transition, animate, column, element_ref, mount, now, row,
    scroll, show, signal, text,
};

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
fn each_axis_may_have_a_scale_of_its_own() {
    let mut scene = Scene::new();
    let bar = row().size(100.0, 10.0).background(RED);
    let bar = bar.scale_axes([0.5, 3.0]);
    let root = column().fill().padding(50.0).child(bar);
    mount(&mut scene, root, 200.0, 200.0, 1.0);

    assert_eq!(fill_at(&scene, 76.0, 41.0), Some(RED));
    assert_eq!(fill_at(&scene, 124.0, 69.0), Some(RED));
    assert_eq!(fill_at(&scene, 74.0, 55.0), None, "half as wide");
    assert_eq!(fill_at(&scene, 100.0, 71.0), None, "three times as tall");
}

fn in_a_mirror(scale: [f32; 2]) -> (Headless, [Node; 2]) {
    let (outer, first) = (element_ref(), element_ref());
    let app = Headless::new(400.0, 400.0, 1.0, move || {
        let first = row().size(20.0, 40.0).background(BLUE).reference(first);
        let first = first.on_tap(|| {}).accessibility_label("first");
        let both = row()
            .size(100.0, 40.0)
            .background(GREEN)
            .scale_axes(scale)
            .reference(outer)
            .child(first);
        column().fill().padding(50.0).child(both)
    });
    let nodes = [outer, first].map(|handle| handle.node().expect("mounted"));
    (app, nodes)
}

#[test]
fn a_mirrored_element_is_touched_and_read_where_it_shows() {
    let (app, [both, first]) = in_a_mirror([-1.0, 1.0]);
    let whole = Rect::new(50.0, 50.0, 100.0, 40.0);
    let at_the_right = Rect::new(130.0, 50.0, 20.0, 40.0);
    assert_eq!(both.frame(), Some(whole));
    assert_eq!(first.frame(), Some(at_the_right));
    assert_eq!(
        app.find("first").expect("seen").frame,
        [130.0, 50.0, 20.0, 40.0]
    );
    assert_eq!(fill_at(app.scene(), 140.0, 70.0), Some(BLUE));
    assert_eq!(fill_at(app.scene(), 60.0, 70.0), Some(GREEN));
}

#[test]
fn an_element_that_is_flat_takes_no_finger() {
    for scale in [[0.0, 1.0], [1.0, 0.0], [0.0, 0.0]] {
        let (mut app, [both, _]) = in_a_mirror(scale);
        let frame = both.frame().expect("it is still there");
        assert_eq!([frame.w, frame.h], [100.0 * scale[0], 40.0 * scale[1]]);
        assert_eq!(fill_at(app.scene(), 100.0, 70.0), None);
        app.tap_at(100.0, 70.0);
        both.set_scale(1.0);
        app.settle();
        assert_eq!(both.frame(), Some(Rect::new(50.0, 50.0, 100.0, 40.0)));
    }
}

#[test]
fn an_element_keeps_its_two_scales_as_it_enters() {
    let shown = signal(false);
    let bar = move || {
        let bar = row().size(100.0, 10.0).background(RED);
        let bar = bar.scale_axes([0.5, 3.0]);
        bar.transition(Transition::fade().scale(0.5).spring(Spring::new(4.0, 1.0)))
    };
    let mut app = Headless::new(200.0, 200.0, 1.0, move || {
        column().fill().child(show(move || shown.get(), bar))
    });
    shown.set(true);
    app.advance(0.05);
    let [wider, taller] = app
        .scene()
        .layers()
        .last()
        .expect("a bar")
        .transform()
        .scale_axes();
    assert!((0.25..0.5).contains(&wider), "{wider}");
    assert!((taller / wider - 6.0).abs() < 1e-3);
    app.settle();
    let last = app.scene().layers().last().expect("a bar").transform();
    assert_eq!(last.scale_axes(), [0.5, 3.0]);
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
fn a_box_with_two_scales_cuts_its_content_with_round_corners() {
    let content = row().size(100.0, 100.0).background(RED);
    let card = column().size(100.0, 100.0).radius(20.0).clip();
    let card = card.scale_axes([2.0, 1.0]).child(content);
    let mut scene = Scene::new();
    let root = column().fill().padding(50.0).child(card);
    mount(&mut scene, root, 200.0, 200.0, 1.0);

    let layer = scene.hit_test(100.0, 100.0).expect("the content").layer;
    let clip = scene[layer].placement().clip.expect("the box that cuts");
    assert_eq!(clip.rect, Rect::new(0.0, 50.0, 200.0, 100.0));
    let corners = clip.round_corners().map(|corner| corner.radius);
    assert_eq!(corners.collect::<Vec<_>>(), [20.0; 4]);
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

fn letters_drawn(scene: &Scene) -> usize {
    let layers = scene.order().iter();
    layers.map(|layer| scene[*layer].glyphs.len()).sum()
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
        letters_drawn(&scene)
    };
    let every = [(0.0, true), (8.0, true), (0.0, false), (8.0, false)];
    assert_eq!(
        every.map(|(height, is_absolute)| glyphs(height, is_absolute)),
        [4; 4]
    );
}

#[test]
fn what_moves_far_in_a_scaled_element_shows_where_it_is_then() {
    let by = signal([0.0, 0.0]);
    let mark = text("mark").offset(by);
    let card = column().size(40.0, 20.0).scale(0.9).child(mark);
    let page = scroll().child(row().height(3_000.0)).child(card);
    let mut scene = Scene::new();
    mount(&mut scene, page.size(200.0, 100.0), 200.0, 100.0, 1.0);
    flush::flush(&mut scene, 200.0, 100.0, 1.0);
    assert_eq!(letters_drawn(&scene), 0, "it is far below");
    by.set([0.0, -3_260.0]);
    flush::flush(&mut scene, 200.0, 100.0, 1.0);
    assert_eq!(letters_drawn(&scene), 4);
}

#[test]
fn an_element_shows_to_its_ends_when_it_is_turned_or_grown_many_times() {
    let drawn = |turn: f32, grown: f32| {
        let end = text("mark").absolute().right(0.0);
        let bar = row()
            .absolute()
            .top(3_000.0)
            .left(-400.0)
            .size(1_000.0, 20.0);
        let bar = bar.rotation(turn).scale(grown).child(end);
        let page = scroll().child(row().height(6_000.0)).child(bar);
        let at = signal(3_010.0 + f64::from(grown) * 480.0 - 50.0);
        let mut scene = Scene::new();
        let page = page.size(200.0, 100.0).position(at);
        mount(&mut scene, page, 200.0, 100.0, 1.0);
        flush::flush(&mut scene, 200.0, 100.0, 1.0);
        letters_drawn(&scene)
    };
    assert_eq!([drawn(FRAC_PI_2, 1.0), drawn(FRAC_PI_2, 4.0)], [4, 4]);
}

#[test]
fn a_map_takes_an_element_from_its_corner_and_what_is_in_it_along() {
    let mut scene = Scene::new();
    let inside = row().size(10.0, 10.0).background(BLUE).offset([0.0, 0.0]);
    let bar = row().size(40.0, 10.0).background(RED).child(inside);
    let quarter = [0.0, 2.0, -2.0, 0.0, 30.5, 5.25];
    let root = column().fill().padding(50.0).child(bar.mapped(quarter));
    mount(&mut scene, root, 200.0, 200.0, 1.0);

    let upright = Rect::new(60.5, 55.25, 20.0, 80.0);
    let inside = |x: f32, y: f32| [x * upright.w + upright.x, y * upright.h + upright.y];
    for (at, color) in [
        ([0.1, 0.05], BLUE),
        ([0.9, 0.2], BLUE),
        ([0.5, 0.3], RED),
        ([0.98, 0.98], RED),
    ] {
        let [x, y] = inside(at[0], at[1]);
        assert_eq!(fill_at(&scene, x, y), Some(color), "at {x} {y}");
    }
    assert_eq!(fill_at(&scene, 60.0, 80.0), None, "it is not rounded");
    assert_eq!(fill_at(&scene, 81.0, 80.0), None);
}

#[test]
fn a_map_that_follows_a_signal_is_played_as_frames_would_show_it() {
    let turned = |time: f32| {
        let (sin, cos) = (time * FRAC_PI_2).sin_cos();
        [cos, sin, -sin, cos, 40.0 * time, 10.5]
    };
    let time = signal(0.0_f32);
    let mut app = Headless::new(120.0, 120.0, 1.0, move || {
        let bar = row().size(40.0, 10.0).background(RED);
        let bar = bar.mapped(move || turned(time.get()));
        column().fill().padding(30.0).child(bar)
    });
    animate(time, 1.0, (1.0, Curve::LINEAR));
    app.play(0.5);
    let scene = app.scene();
    let mut layers = scene.layers().iter();
    let moving = layers.find(|layer| layer.track().is_some());
    let shown = moving.expect("a track").placement_at(now());
    let [a, b, c, d, x, y] = turned(0.5);
    let expected = |at: [f32; 2]| {
        [
            30.0 + a * at[0] + c * at[1] + x,
            30.0 + b * at[0] + d * at[1] + y,
        ]
    };
    for at in [[0.0, 0.0], [40.0, 0.0], [40.0, 10.0]] {
        let [left, top] = shown.offset;
        let place = shown.transform.apply([left + at[0], top + at[1]]);
        let expected = expected(at);
        let off = (place[0] - expected[0]).hypot(place[1] - expected[1]);
        assert!(off < 0.02, "{place:?} and {expected:?}");
    }
}

#[test]
fn what_leaps_as_the_compositor_plays_it_is_never_half_way() {
    let time = signal(0.0_f32);
    let mut app = Headless::new(120.0, 120.0, 1.0, move || {
        let bar = row().size(10.0, 10.0).background(RED);
        let bar = bar.mapped(move || {
            let there = if time.get() < 0.5 { 0.0 } else { 80.0 };
            [1.0, 0.0, 0.0, 1.0, there + 20.0 * time.get(), 0.0]
        });
        column()
            .fill()
            .child(bar.opacity(move || if time.get() < 0.75 { 1.0 } else { 0.0 }))
    });
    animate(time, 1.0, (1.0, Curve::LINEAR));
    let mut seen = Vec::new();
    app.play(0.2);
    for _ in 0..700 {
        app.play(0.001);
        let mut layers = app.scene().layers().iter();
        let moving = layers.find(|layer| layer.track().is_some());
        let place = moving.expect("a track").placement_at(now());
        let x = place.transform.apply(place.offset)[0];
        assert!(!(12.0..88.0).contains(&x), "{x}");
        assert!([0.0, 1.0].contains(&place.opacity), "{}", place.opacity);
        seen.push((x > 50.0, place.opacity > 0.5));
    }
    seen.dedup();
    assert_eq!(seen, [(false, true), (true, true), (true, false)]);
}

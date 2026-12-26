use aratu_scene::{Rect, Scene};

use super::{BLUE, GREEN, RED, quad_at, settle};
use crate::host::{flush, mounting, scrolling, testing};
use crate::{Corners, Element, Headless, Insets, column, row, scroll, show, signal, text};

fn framed_list() -> Element {
    column()
        .fill()
        .child(row().height(20.0).background(BLUE))
        .child(
            scroll()
                .overscroll(false)
                .children((0..10).map(|_| row().height(30.0).background(RED))),
        )
        .child(row().height(10.0).background(GREEN))
}

#[test]
fn a_scroll_element_shows_its_children_only_inside_its_box() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, framed_list());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    assert_eq!(
        quad_at(&scene, 50.0, 25.0).0,
        Rect::new(0.0, 20.0, 100.0, 30.0)
    );
    assert_eq!(quad_at(&scene, 50.0, 85.0).1.fill, RED, "the third row");
    assert_eq!(
        quad_at(&scene, 50.0, 95.0).1.fill,
        GREEN,
        "the rows that do not fit are cut where the footer starts"
    );
}

#[test]
fn what_stays_while_its_scroll_element_moves_is_drawn_where_it_is() {
    let beside = signal(0.0);
    let mut app = Headless::new(200.0, 100.0, 1.0, move || {
        let card = row().size(50.0, 20.0).background(RED);
        let card = card.child(row().size(10.0, 10.0).background(BLUE));
        let left = move || Insets {
            left: 40.0 - beside.get(),
            ..Insets::default()
        };
        row()
            .fill()
            .child(row().width(beside))
            .child(scroll().grow(1.0).padding_edges(left).child(card))
    });
    let drawn = |app: &Headless| {
        let [card, mark] = [45.0, 12.0].map(|x| quad_at(app.scene(), 40.0 + x, 5.0).0);
        (card, mark)
    };
    let before = drawn(&app);
    assert_eq!(before.0, Rect::new(40.0, 0.0, 50.0, 20.0));
    beside.set(40.0);
    app.settle();
    assert_eq!(drawn(&app), before);
}

#[test]
fn a_clipped_element_hides_what_is_outside_and_never_scrolls() {
    let (taps, pushed) = (signal(0), signal(0.0));
    let mut app = Headless::new(100.0, 100.0, 1.0, move || {
        let tall = row()
            .height(200.0)
            .shrink(0.0)
            .background(RED)
            .offset(move || [0.0, pushed.get()])
            .on_tap(move || taps.update(|taps| *taps += 1));
        column()
            .fill()
            .child(column().clip().height(40.0).shrink(0.0).child(tall))
    });
    assert_eq!(quad_at(app.scene(), 50.0, 39.0).1.fill, RED);
    assert!(app.scene().hit_test(50.0, 41.0).is_none());
    app.tap_at(50.0, 60.0);
    assert_eq!(taps.get(), 0);
    app.tap_at(50.0, 20.0);
    assert_eq!(taps.get(), 1);

    app.drag([50.0, 30.0], [50.0, 5.0], 0.1);
    app.settle();
    let top = quad_at(app.scene(), 50.0, 20.0).0;
    assert_eq!(top, Rect::new(0.0, 0.0, 100.0, 200.0), "it did not move");

    pushed.set(30.0);
    app.settle();
    assert!(app.scene().hit_test(50.0, 20.0).is_none());
    assert_eq!(quad_at(app.scene(), 50.0, 35.0).1.fill, RED);
}

#[test]
fn an_element_clips_each_corner_as_round_as_it_is() {
    let app = Headless::new(100.0, 100.0, 2.0, || {
        let card = column().clip().size(80.0, 60.0).radius(20.0);
        let card = card.corner_radius(Corners::TOP_RIGHT, 0.0);
        let card = card.corner_radius(Corners::BOTTOM_RIGHT, 6.0);
        column().child(card.child(row().fill().background(RED)))
    });
    let is_red = |x: f32, y: f32| app.scene().hit_test(x, y).is_some();
    let along = [2.0, 4.0, 8.0];
    let left = along.map(|by| [is_red(by, by), is_red(by, 60.0 - by)]);
    assert_eq!(left, [[false; 2], [false; 2], [true; 2]]);
    let right = along.map(|by| [is_red(80.0 - by, by), is_red(80.0 - by, 60.0 - by)]);
    assert_eq!(right, [[true; 2]; 3]);
    assert!(!is_red(79.0, 59.0) && is_red(79.5, 0.5));
}

#[test]
fn an_element_clips_inside_of_its_border_and_along_its_corners() {
    let band = || row().height(30.0).shrink(0.0).background(RED);
    let card = || column().clip().size(80.0, 60.0).shrink(0.0).child(band());
    let mut app = Headless::new(100.0, 100.0, 2.0, move || {
        let round = card().radius(16.0).border(2.0, BLUE).background(GREEN);
        let edge = Insets {
            top: 4.0,
            ..Insets::default()
        };
        column()
            .child(scroll().size(100.0, 50.0).shrink(0.0).child(round))
            .child(card().border_edges(edge, BLUE).height(20.0))
    });
    let fill = |app: &Headless, x: f32, y: f32| {
        let hit = app.scene().hit_test(x, y)?;
        app.scene()[hit.layer]
            .quads
            .style(hit.quad)
            .map(|style| style.fill)
    };
    assert_eq!(fill(&app, 40.0, 1.0), Some(GREEN), "the border");
    assert_eq!(fill(&app, 40.0, 3.0), Some(RED));
    assert_eq!(fill(&app, 4.5, 4.5), Some(GREEN), "past the corner");
    assert_eq!(fill(&app, 7.0, 7.0), Some(RED));
    assert_ne!(fill(&app, 40.0, 53.0), Some(RED), "the edge at the top");
    assert_eq!(fill(&app, 40.0, 55.0), Some(RED));
    app.drag([40.0, 40.0], [40.0, 20.0], 0.5);
    app.settle();
    assert_eq!(
        fill(&app, 7.0, 1.0),
        Some(RED),
        "the corner went up with it"
    );
}

#[test]
fn scrolling_moves_a_layer_and_places_no_node() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, framed_list());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    settle(&mut scene);

    assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 45.0));
    assert_eq!(flush::flush(&mut scene, 100.0, 100.0, 1.0), 0);

    assert_eq!(
        quad_at(&scene, 50.0, 25.0).0,
        Rect::new(0.0, 5.0, 100.0, 30.0),
        "the second row is under the point now"
    );
    let content = scene.hit_test(50.0, 25.0).unwrap().layer;
    assert!(
        !scene[content].quads.is_dirty(),
        "no rectangle was rewritten"
    );
}

#[test]
fn layout_moves_an_element_with_layers_and_writes_none_of_its_content_again() {
    let (above, opened) = (signal(20.0), signal(true));
    let card = row()
        .size(80.0, 40.0)
        .shrink(0.0)
        .background(RED)
        .offset(move || [0.0, 0.0])
        .child(text("5"))
        .child(show(
            move || opened.get(),
            || row().padding(2.0).background(BLUE).child(text("7")),
        ));
    let list = scroll()
        .height(60.0)
        .children((0..4).map(|row| text(row.to_string()).padding(9.0).background(GREEN)));
    let root = column()
        .fill()
        .child(row().shrink(0.0).height(move || above.get()))
        .child(card)
        .child(list);
    let mut scene = Scene::new();
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 300.0, 2.0);
    let seen = |scene: &Scene| [30.0, 70.0].map(|y| scene.hit_test(5.0, y).is_some());
    assert_eq!(seen(&scene), [true, true]);
    for layer in scene.layers_mut() {
        layer.forget_changes();
    }

    above.set(150.0);
    flush::flush(&mut scene, 100.0, 300.0, 2.0);
    assert_eq!(seen(&scene), [false, false]);
    assert_eq!(quad_at(&scene, 5.0, 155.0).1.fill, RED);
    assert_eq!(quad_at(&scene, 5.0, 200.0).1.fill, GREEN);
    for layer in scene.layers() {
        assert!(!layer.quads.is_dirty() && !layer.glyphs.is_dirty());
    }
}

#[test]
fn scrolling_stops_at_both_ends() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, framed_list());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 1_000.0));
    assert!(
        !scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 1.0),
        "already at the end"
    );
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(
        quad_at(&scene, 50.0, 85.0).0,
        Rect::new(0.0, 60.0, 100.0, 30.0),
        "the last row ends where the box ends"
    );

    assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, -1_000.0));
    assert!(
        !scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, -1.0),
        "already at the start"
    );
    assert!(
        !scrolling::scroll_at(&scene, 50.0, 10.0, 0.0, 10.0),
        "the header does not scroll"
    );
}

fn long_list() -> Element {
    scroll()
        .fill()
        .children((0..100).map(|_| row().height(30.0).background(RED)))
}

fn fling(scene: &Scene, from: f32) -> bool {
    testing::drag_begin(scene, 50.0, from, 0.0);
    for step in 1..=8 {
        testing::drag_move(50.0, from - 10.0 * step as f32, 0.01 * f64::from(step));
    }
    testing::drag_end(0.08)
}

pub(super) fn scrolled(scene: &mut Scene, layer: usize) -> f32 {
    flush::flush(scene, 100.0, 100.0, 1.0);
    -scene.layers()[layer].offset()[1]
}

#[test]
fn a_touch_scrolls_once_it_travels_past_the_slop() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, long_list());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    assert!(!testing::drag_begin(&scene, 50.0, 80.0, 0.0));
    assert!(
        !testing::drag_move(50.0, 75.0, 0.01),
        "five points is still a tap"
    );
    assert!(testing::drag_move(50.0, 60.0, 0.02), "twenty is a scroll");
    assert_eq!(scrolled(&mut scene, 1), 0.0, "which starts from here");

    assert!(testing::drag_move(50.0, 40.0, 0.03));
    assert_eq!(scrolled(&mut scene, 1), 20.0);
}

#[test]
fn a_fast_release_coasts_and_comes_to_rest() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, long_list());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    assert!(fling(&scene, 90.0), "1,000 points per second");
    let released = scrolled(&mut scene, 1);
    assert_eq!(released, 70.0);

    let mut frames = 0;
    while testing::coast(1.0 / 120.0) {
        frames += 1;
        assert!(frames < 2_000, "it never came to rest");
    }
    let coasted = scrolled(&mut scene, 1) - released;
    let expected = if cfg!(target_os = "android") {
        194.0..=195.0
    } else {
        494.0..=495.0
    };
    assert!(
        expected.contains(&coasted),
        "a release at 1,000 points per second should coast {expected:?}, got {coasted}"
    );
}

#[test]
fn a_touch_stops_content_that_is_coasting() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, long_list());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(fling(&scene, 90.0));
    assert!(testing::coast(1.0 / 120.0));

    assert!(
        testing::drag_begin(&scene, 50.0, 50.0, 1.0),
        "the touch caught it"
    );

    assert!(!testing::coast(1.0 / 120.0));
    assert!(
        !testing::drag_end(1.2),
        "lifting without moving leaves it at rest"
    );
}

#[test]
fn a_fling_starts_at_release_even_if_the_last_frame_was_long_ago() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, long_list());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(fling(&scene, 90.0));
    let released = scrolled(&mut scene, 1);
    assert!(scrolling::advance_inertia(30.0, Some(0.09)));
    let traveled = scrolled(&mut scene, 1) - released;
    assert!((8.0..=11.0).contains(&traveled));
}

#[test]
fn coasting_ends_where_the_content_ends() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, framed_list());
    let start = scrolled(&mut scene, 1);
    assert!(fling(&scene, 85.0));

    let mut frames = 0;
    while testing::coast(1.0 / 120.0) {
        frames += 1;
    }

    assert_eq!(scrolled(&mut scene, 1) - start, 230.0);
    assert!(
        frames < 60,
        "it stopped at the edge instead of pushing on it"
    );
}

#[test]
fn a_position_signal_follows_the_scrolling_and_leads_it() {
    let mut scene = Scene::new();
    let position = signal(0.0_f64);
    let rows = (0..10).map(|_| row().height(30.0).background(RED));
    let root = column()
        .fill()
        .child(scroll().position(position).children(rows));
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 45.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 45.0, "scrolling wrote the signal");

    position.set(100.0);
    assert_eq!(
        scrolled(&mut scene, 1),
        100.0,
        "writing the signal scrolled"
    );

    position.set(10_000.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 200.0, "cut to where the content ends");
}

#[test]
fn what_comes_after_a_scroll_element_paints_above_its_content() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, framed_list());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    let layer = |y: f32| scene.hit_test(50.0, y).unwrap().layer.index();
    assert_eq!([layer(10.0), layer(50.0), layer(95.0)], [0, 1, 2]);
}

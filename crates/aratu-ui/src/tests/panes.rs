//! Scroll elements: what they show, and how a finger moves them.

use aratu_scene::{Rect, Scene};

use super::{BLUE, GREEN, RED, quad_at, settle};
use crate::host::{gestures, mounting, placing, scrolling, testing};
use crate::{Element, column, row, scroll, signal};

/// A 20-point header, ten 30-point rows that scroll, and a 10-point footer.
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
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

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
fn scrolling_moves_a_layer_and_places_no_node() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, framed_list());
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    settle(&mut scene);

    assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 45.0));
    assert_eq!(placing::flush(&mut scene, 100.0, 100.0, 1.0), 0);

    assert_eq!(
        quad_at(&scene, 50.0, 25.0).0,
        Rect::new(0.0, 50.0, 100.0, 30.0),
        "the second row is under the point now"
    );
    let content = scene.hit_test(50.0, 25.0).unwrap().layer;
    assert_eq!(scene[content].offset(), [0.0, -45.0]);
    assert!(
        !scene[content].quads.is_dirty(),
        "no rectangle was rewritten"
    );
}

#[test]
fn scrolling_stops_at_both_ends() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, framed_list());
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

    assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 1_000.0));
    assert!(
        !scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 1.0),
        "already at the end"
    );
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(
        quad_at(&scene, 50.0, 85.0).0,
        Rect::new(0.0, 290.0, 100.0, 30.0),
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

/// A hundred 30-point rows scrolling in the whole view.
fn long_list() -> Element {
    scroll()
        .fill()
        .children((0..100).map(|_| row().height(30.0).background(RED)))
}

/// A touch that goes down at `from`, travels up 80 points in 80 ms and lifts.
fn fling(scene: &Scene, from: f32) -> bool {
    gestures::drag_begin(scene, 50.0, from, 0.0);
    for step in 1..=8 {
        gestures::drag_move(50.0, from - 10.0 * step as f32, 0.01 * f64::from(step));
    }
    gestures::drag_end(0.08)
}

pub(super) fn scrolled(scene: &mut Scene, layer: usize) -> f32 {
    placing::flush(scene, 100.0, 100.0, 1.0);
    -scene.layers()[layer].offset()[1]
}

#[test]
fn a_touch_scrolls_once_it_travels_past_the_slop() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, long_list());
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

    assert!(!gestures::drag_begin(&scene, 50.0, 80.0, 0.0));
    assert!(
        !gestures::drag_move(50.0, 75.0, 0.01),
        "five points is still a tap"
    );
    assert!(gestures::drag_move(50.0, 60.0, 0.02), "twenty is a scroll");
    assert_eq!(scrolled(&mut scene, 1), 0.0, "which starts from here");

    assert!(gestures::drag_move(50.0, 40.0, 0.03));
    assert_eq!(scrolled(&mut scene, 1), 20.0);
}

#[test]
fn a_fast_release_coasts_and_comes_to_rest() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, long_list());
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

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
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(fling(&scene, 90.0));
    assert!(testing::coast(1.0 / 120.0));

    assert!(
        gestures::drag_begin(&scene, 50.0, 50.0, 1.0),
        "the touch caught it"
    );

    assert!(!testing::coast(1.0 / 120.0));
    assert!(
        !gestures::drag_end(1.2),
        "lifting without moving leaves it at rest"
    );
}

#[test]
fn a_fling_starts_at_release_even_if_the_last_frame_was_long_ago() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, long_list());
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(fling(&scene, 90.0));
    let released = scrolled(&mut scene, 1);
    assert!(scrolling::coast_at(30.0, 0.09));
    let traveled = scrolled(&mut scene, 1) - released;
    assert!((8.0..=11.0).contains(&traveled));
}

#[test]
fn coasting_ends_where_the_content_ends() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, framed_list());
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(fling(&scene, 85.0));

    let mut frames = 0;
    while testing::coast(1.0 / 120.0) {
        frames += 1;
    }

    assert_eq!(scrolled(&mut scene, 1), 230.0);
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
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

    scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 45.0);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 45.0, "scrolling wrote the signal");

    position.set(100.0);
    assert_eq!(
        scrolled(&mut scene, 1),
        100.0,
        "writing the signal scrolled"
    );

    position.set(10_000.0);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 200.0, "cut to where the content ends");
}

#[test]
fn what_comes_after_a_scroll_element_paints_above_its_content() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, framed_list());
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

    let layer = |y: f32| scene.hit_test(50.0, y).unwrap().layer.index();
    assert_eq!([layer(10.0), layer(50.0), layer(95.0)], [0, 1, 2]);
}

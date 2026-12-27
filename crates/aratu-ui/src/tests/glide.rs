use std::time::{Duration, Instant};

use aratu_scene::Scene;

use crate::host::{baking, flush, scrolling, testing};
use crate::{
    Element, Headless, Rgba, Signal, clock, column, fling, horizontal_scroll, list, measured_list,
    mount, row, scroll, signal, text,
};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const VIEW: (f32, f32) = (400.0, 800.0);

fn flush(scene: &mut Scene) {
    flush::flush(scene, VIEW.0, VIEW.1, 1.0);
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, VIEW.0, VIEW.1, 1.0);
    scene
}

fn swipe(scene: &mut Scene, by: f32) {
    let from = 400.0 - by / 2.0;
    testing::drag_begin(scene, 200.0, from, 0.0);
    for step in 1..=5 {
        let part = step as f32 / 5.0;
        testing::drag_move(200.0, from + by * part, 0.01 * f64::from(step));
        flush(scene);
    }
    assert!(testing::drag_end(0.05), "it coasts");
}

fn stripe(index: Signal<usize>) -> Element {
    row()
        .height(100.0)
        .background(move || match index.get() % 2 {
            0 => RED,
            _ => Rgba::BLACK,
        })
}

fn tracks(scene: &Scene) -> Vec<(usize, Vec<f32>)> {
    let layers = scene.layers().iter().enumerate();
    let moving = layers.filter_map(|(at, layer)| Some((at, layer.track()?)));
    let heights = moving.map(|(at, track)| {
        let places = track.places().iter();
        (at, places.map(|place| place.offset[1]).collect())
    });
    heights.collect()
}

#[test]
fn a_paged_element_is_told_its_way_to_the_page_and_ends_there() {
    let position = signal(0.0);
    let pages = (0..8).map(|_| row().height(VIEW.1).shrink(0.0).background(RED));
    let mut scene = open(scroll().paged().position(position).fill().children(pages));
    swipe(&mut scene, -200.0);

    let start = Instant::now();
    assert!(baking::bake(&mut scene));
    let tracks = tracks(&scene);
    let places = &tracks[0].1;
    assert_eq!(*places.last().expect("a way"), -VIEW.1, "one page on");
    assert!(places.iter().all(|at| *at >= -VIEW.1), "never past it");

    baking::unbake_at(start);
    flush(&mut scene);
    for (step, place) in places.iter().enumerate().skip(1) {
        testing::coast(1.0 / 120.0);
        flush(&mut scene);
        let shown = scene.layers()[tracks[0].0].offset()[1];
        assert!((shown - place).abs() <= 1.0, "{step}: {shown} and {place}");
    }
    assert_eq!(position.get(), f64::from(VIEW.1));
}

#[test]
fn a_coasting_element_is_told_to_go_where_frames_would_take_it() {
    for by in [-200.0, 200.0] {
        let rows = (0..60).map(|_| row().height(100.0).shrink(0.0).background(RED));
        let mut scene = open(scroll().fill().scroll_indicator(RED).children(rows));
        scrolling::scroll_at(&scene, 200.0, 400.0, 0.0, 1_000.0);
        flush(&mut scene);
        swipe(&mut scene, by);

        let start = Instant::now();
        assert!(baking::bake(&mut scene));
        assert!(!scrolling::needs_inertia_frames(), "no frame is needed");
        let tracks = tracks(&scene);
        assert_eq!(tracks.len(), 2, "the content and its thumb");

        baking::unbake_at(start);
        flush(&mut scene);
        assert!(scrolling::needs_inertia_frames(), "frames move it again");
        for step in 1..tracks[0].1.len() {
            testing::coast(1.0 / 120.0);
            flush(&mut scene);
            for (layer, places) in &tracks {
                let shown = scene.layers()[*layer].offset()[1];
                let expected = places[step];
                assert!(
                    (shown - expected).abs() <= 1.0,
                    "{step}: {shown} and {expected}"
                );
            }
        }
        assert!(!scrolling::needs_inertia_frames(), "both end at once");
    }
}

#[test]
fn a_thumb_is_in_sight_all_along_a_glide() {
    let position = signal(0.0);
    let rows = (0..60).map(|_| row().height(100.0).shrink(0.0).background(RED));
    let list = scroll().fill().scroll_indicator(RED).position(position);
    let mut scene = open(list.children(rows));
    let thumb = *scene.order().last().expect("the thumb's layer");
    testing::fade_thumbs_after(&mut scene, Duration::from_secs(2));
    assert_eq!(scene[thumb].opacity(), 0.0);

    fling(position, 2_000.0);
    testing::coast(0.0);
    assert!(baking::bake(&mut scene));

    let rest = testing::next_glide_event().expect("something is on its way");
    let track = scene[thumb].track().expect("it goes along");
    let shown = track.places().iter().skip(1);
    assert!(shown.clone().count() > 100 && shown.clone().all(|place| place.opacity == 1.0));
    let stays = testing::next_indicator_fade().expect("it fades later") - rest;
    assert!(
        (280..=300).contains(&stays.as_millis()),
        "{stays:?} at rest"
    );
}

#[test]
fn rows_are_mounted_before_they_show_and_seldom() {
    let position = signal(0.0);
    let mut scene = open(list(10_000, 100.0, stripe).fill().position(position));
    fling(position, 12_000.0);
    testing::coast(0.0);
    assert!(baking::bake(&mut scene));
    let due = testing::next_glide_event().expect("something is on its way");
    let ahead = due.saturating_duration_since(Instant::now());
    assert!(
        ahead.as_millis() >= 40,
        "no rows for what comes in {ahead:?}"
    );

    let (mut wakes, mut gone) = (0, Duration::ZERO);
    while baking::is_baked() {
        let now = Instant::now();
        let due = testing::next_glide_event().expect("something is on its way");
        let wait = due.saturating_duration_since(now);
        let bare = testing::bare_for(wait);
        assert_eq!(bare, 0, "steps with a row missing, {gone:?} in");
        testing::pass(wait);
        gone += wait;
        baking::update_signals(Instant::now());
        flush(&mut scene);
        wakes += 1;
        assert!(wakes < 200, "it never ends");
    }

    assert!((2.5..4.5).contains(&gone.as_secs_f32()), "{gone:?}");
    assert!(wakes < 60, "{wakes} wakes in place of 420 frames");
    assert!(position.get() > 5_900.0, "{}", position.get());
    assert!(!scrolling::needs_inertia_frames());
}

fn places_of_letters(scene: &Scene) -> Vec<f32> {
    let mut places = Vec::new();
    for layer in scene.layers() {
        let down = layer.placement_at(clock::now()).offset[1];
        let letters = layer.glyphs.rects().iter().filter(|rect| rect.w > 0.0);
        places.extend(letters.map(|rect| rect.y + down));
    }
    places.retain(|place| (0.0..VIEW.1).contains(place));
    places.sort_by(f32::total_cmp);
    places
}

#[test]
fn texts_in_what_scrolls_across_are_drawn_before_they_show() {
    const ROW: f32 = 60.0;
    let position = signal(0.0);
    let mut app = Headless::new(VIEW.0, VIEW.1, 1.0, move || {
        let shelf = |at: usize| {
            let shelf = horizontal_scroll().height(ROW).shrink(0.0);
            shelf.child(text(format!("shelf {at}")))
        };
        let page = scroll().fill().position(position);
        page.children((0..50).map(shelf))
    });
    fling(position, 5_000.0);
    for frame in 0..200 {
        app.play(1.0 / 120.0);
        let places = places_of_letters(app.scene());
        let is_filled = places.windows(2).all(|pair| pair[1] - pair[0] <= ROW);
        let last = places.last().copied().unwrap_or_default();
        assert!(
            is_filled && last > VIEW.1 - ROW - 20.0,
            "{last} in frame {frame}"
        );
    }
    assert!(position.get() > 1_500.0, "{}", position.get());
}

#[test]
fn a_finger_stops_a_glide_where_it_shows() {
    let position = signal(0.0);
    let mut scene = open(list(10_000, 100.0, stripe).fill().position(position));
    fling(position, 2_000.0);
    testing::coast(0.0);
    assert!(baking::bake(&mut scene));

    testing::pass(Duration::from_millis(250));
    baking::update_signals(Instant::now());
    let shown = position.get();
    let expected = 2_000.0 * (1.0 - (-2.002_f64 * 0.25).exp()) / 2.002;
    if cfg!(not(target_os = "android")) {
        assert!((shown - expected).abs() < 25.0, "{shown} for {expected}");
    }
    baking::unbake();
    flush(&mut scene);
    testing::drag_begin(&scene, 200.0, 400.0, 0.0);

    assert!(!scrolling::needs_inertia_frames(), "the finger holds it");
    assert!((position.get() - shown).abs() < 25.0);
    let layer = scene.hit_test(200.0, 400.0).expect("a row").layer;
    assert!((f64::from(scene[layer].offset()[1]) + position.get()).abs() <= 1.0);
}

#[test]
fn the_position_written_during_a_glide_ends_it() {
    let position = signal(0.0);
    let mut scene = open(list(10_000, 100.0, stripe).fill().position(position));
    fling(position, 4_000.0);
    testing::coast(0.0);
    assert!(baking::bake(&mut scene));

    position.set(500.0);
    flush(&mut scene);

    assert!(!baking::is_baked() && !scrolling::needs_inertia_frames());
    assert_eq!(position.get(), 500.0);
    let layer = scene.hit_test(200.0, 400.0).expect("a row").layer;
    assert_eq!(scene[layer].offset(), [0.0, -500.0]);
}

#[test]
fn what_only_moves_with_the_position_goes_along() {
    let position = signal(0.0);
    let header = row()
        .size(400.0, 80.0)
        .background(RED)
        .offset(move || [0.0, -position.get() as f32 * 0.5]);
    let rows = list(1_000, 100.0, stripe).grow(1.0).position(position);
    let mut scene = open(column().fill().child(header).child(rows));
    fling(position, 1_000.0);
    testing::coast(0.0);

    assert!(baking::bake(&mut scene));

    let tracks = tracks(&scene);
    assert_eq!(tracks.len(), 2, "the header and the list");
    let moved = |(_, places): &(usize, Vec<f32>)| places[places.len() - 1] - places[0];
    let moved: Vec<f32> = tracks.iter().map(moved).collect();
    assert!((moved[1] - moved[0] * 2.0).abs() <= 2.0, "{moved:?}");
}

#[test]
fn a_glide_whose_position_is_read_stays_on_frames() {
    let position = signal(0.0);
    let page = column()
        .fill()
        .child(text(move || format!("{:.0} points", position.get())))
        .child(list(1_000, 100.0, stripe).grow(1.0).position(position));
    let mut scene = open(page);
    fling(position, 1_000.0);
    testing::coast(0.0);

    assert!(!baking::bake(&mut scene));

    assert!(scrolling::needs_inertia_frames());
    assert!(tracks(&scene).is_empty());
}

#[test]
fn a_list_that_learns_its_heights_stays_on_frames() {
    let position = signal(0.0);
    let mut scene = open(measured_list(1_000, 90.0, stripe).fill().position(position));
    fling(position, 1_000.0);
    testing::coast(0.0);

    assert!(!baking::bake(&mut scene));
    assert!(scrolling::needs_inertia_frames());
}

#[test]
fn rows_that_move_parts_of_their_own_are_told_with_the_list() {
    let part = |index| stripe(index).width(50.0).opacity(0.5);
    let faded = move |index: Signal<usize>| stripe(index).child(part(index));
    let position = signal(0.0);
    let mut scene = open(list(1_000, 100.0, faded).fill().position(position));
    fling(position, 3_000.0);
    testing::coast(0.0);
    assert!(baking::bake(&mut scene));
    let before = tracks(&scene).len();

    testing::pass(Duration::from_millis(120));
    baking::update_signals(Instant::now());
    flush(&mut scene);
    assert!(!baking::is_baked(), "a new row has a layer without a track");
    assert!(scrolling::needs_inertia_frames());

    assert!(baking::bake(&mut scene), "baked again in the same frame");
    assert!(tracks(&scene).len() > before);
}

#[test]
fn nothing_is_told_while_a_finger_moves_something() {
    let position = signal(0.0);
    let other = list(1_000, 100.0, stripe).height(200.0).shrink(0.0);
    let page = column()
        .fill()
        .child(list(1_000, 100.0, stripe).grow(1.0).position(position))
        .child(other);
    let mut scene = open(page);
    fling(position, 1_000.0);
    testing::coast(0.0);
    testing::drag_begin(&scene, 200.0, 780.0, 0.0);
    testing::drag_move(200.0, 740.0, 0.05);
    flush(&mut scene);

    assert!(!baking::bake(&mut scene));
    testing::drag_end(1.0);
    assert!(baking::bake(&mut scene));
}

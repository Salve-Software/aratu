use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_scene::{Placement, Scene, Track};

use crate::host::wishes::wishes;
use crate::host::{baking, environment, flush, scrolling, testing};
use crate::root::Root;
use crate::{
    AppState, Element, Headless, Node, Rgba, Signal, Spring, Stack, Transition, animate, animation,
    clock, column, element_ref, mount, repeat, row, scroll, show, signal, spring, stack, text,
};

const RED: Rgba = Rgba::rgb(255, 0, 0);

fn flush(scene: &mut Scene) {
    flush::flush(scene, 400.0, 800.0, 1.0);
}

fn tracks(scene: &Scene) -> Vec<(usize, Track)> {
    let layers = scene.layers().iter().enumerate();
    layers
        .filter_map(|(at, layer)| Some((at, layer.track()?.clone())))
        .collect()
}

fn near(a: &Placement, b: &Placement) -> bool {
    let close = |a: f32, b: f32| (a - b).abs() <= 4.0;
    close(a.offset[0], b.offset[0])
        && close(a.offset[1], b.offset[1])
        && close(a.transform.matrix[0] * 100.0, b.transform.matrix[0] * 100.0)
        && (a.opacity - b.opacity).abs() < 0.01
        && a.clip.is_some() == b.clip.is_some()
        && a.clip_rect()
            .zip(b.clip_rect())
            .is_none_or(|(a, b)| close(a.x, b.x) && close(a.w, b.w))
}

fn page(color: Rgba) -> Element {
    let rows = (0..40).map(|_| row().size(400.0, 50.0).background(RED));
    column()
        .fill()
        .background(color)
        .child(scroll().fill().scroll_indicator(RED).children(rows))
}

#[test]
fn a_baked_transition_goes_where_frames_would_take_it() {
    clock::set_override(Some(clock::now()));
    let nav = Stack::new(Rgba::WHITE);
    let mut scene = Scene::new();
    mount(&mut scene, stack(nav, page), 400.0, 800.0, 1.0);
    nav.push(Rgba::BLACK);
    flush(&mut scene);

    assert!(baking::bake(&mut scene));
    assert!(!animation::needs_frames(), "no frame is needed");
    let tracks = tracks(&scene);
    assert!(
        tracks.len() >= 6,
        "both screens, their lists and thumbs, the shade"
    );
    baking::unbake();
    flush(&mut scene);
    assert!(animation::needs_frames(), "frames move it again");
    assert!(!scene.is_playing());

    let steps = tracks[0].1.places().len();
    assert!((30..120).contains(&steps), "{steps} steps");
    for step in 1..steps {
        animation::advance(1.0 / 120.0);
        flush(&mut scene);
        for (layer, track) in &tracks {
            let expected = scene.layers()[*layer].placement();
            let baked = track.places()[step];
            assert!(
                near(&expected, &baked),
                "{step}: {expected:?} and {baked:?}"
            );
        }
    }
    clock::set_override(None);
}

#[test]
fn a_baked_animation_is_over_when_its_track_is() {
    let away = signal(0.0_f32);
    let mut scene = Scene::new();
    let card = row()
        .size(100.0, 40.0)
        .background(RED)
        .offset(move || [away.get(), 0.0]);
    mount(&mut scene, column().fill().child(card), 400.0, 800.0, 1.0);
    animate(away, 200.0, 0.5);
    let before = Instant::now();

    assert!(baking::bake(&mut scene));

    let until = animation::next_wake().expect("something is baked");
    let length = until.duration_since(before);
    assert!(
        (Duration::from_millis(495)..Duration::from_millis(530)).contains(&length),
        "{length:?}"
    );
    let [(layer, track)] = &tracks(&scene)[..] else {
        panic!("one layer moves");
    };
    assert_eq!(track.start() + track.duration(), until);
    assert_eq!(
        scene.layers()[*layer].offset(),
        [200.0, 0.0],
        "where it ends"
    );
    assert!(away.get() < 5.0, "where it is: {}", away.get());
}

#[test]
fn a_spring_that_fades_past_full_is_baked_as_a_layer_can_show_it() {
    let lit = signal(0.0_f32);
    let mut scene = Scene::new();
    let card = row()
        .size(100.0, 40.0)
        .background(RED)
        .opacity(move || lit.get());
    mount(&mut scene, column().fill().child(card), 400.0, 800.0, 1.0);
    animate(lit, 1.0, Spring::new(2.0, 0.3));

    assert!(baking::bake(&mut scene));

    let [(_, track)] = &tracks(&scene)[..] else {
        panic!("one layer fades");
    };
    let shown: Vec<f32> = track.places().iter().map(|place| place.opacity).collect();
    assert!(
        shown.iter().all(|opacity| (0.0..=1.0).contains(opacity)),
        "{shown:?}"
    );
}

fn most_seen_on_its_way(card: Element, before: fn(Node), after: fn(Node)) -> f32 {
    let away = signal(0.0_f32);
    let (mut scene, around) = (Scene::new(), element_ref());
    mount(
        &mut scene,
        column().fill().reference(around),
        400.0,
        800.0,
        1.0,
    );
    let card = Node::new(card.size(100.0, 40.0).background(RED));
    before(card);
    around.node().expect("it is mounted").append(card);
    flush(&mut scene);
    after(card);
    card.set_offset(move || [away.get(), 0.0]);
    flush(&mut scene);
    animate(away, 200.0, 0.5);
    assert!(baking::bake(&mut scene));

    let [(_, track)] = &tracks(&scene)[..] else {
        panic!("one layer moves");
    };
    let seen = track.places().iter().map(|place| place.opacity);
    seen.fold(0.0, f32::max)
}

#[test]
fn an_opacity_past_full_moves_as_a_layer_can_show_it() {
    let seen = most_seen_on_its_way(row().opacity(1.2), |_| {}, |_| {});
    assert_eq!(seen, 1.0);
}

#[test]
fn an_opacity_past_full_set_before_it_is_in_the_tree_moves_as_a_layer_can_show_it() {
    let seen = most_seen_on_its_way(row(), |card| card.set_opacity(1.2), |_| {});
    assert_eq!(seen, 1.0);
}

#[test]
fn an_opacity_past_full_set_once_it_is_there_moves_as_a_layer_can_show_it() {
    let seen = most_seen_on_its_way(row(), |_| {}, |card| card.set_opacity(1.2));
    assert_eq!(seen, 1.0);
}

#[test]
fn an_animation_that_does_more_than_move_stays_on_frames() {
    let square = || row().size(10.0, 10.0).background(RED);
    type Other = fn(Signal<f32>) -> Element;
    let others: [(&str, Other); 3] = [
        ("tells how far it is", |part| {
            text(move || format!("{:.0}%", part.get() * 100.0))
        }),
        ("changes a color too", |part| {
            let color = move || RED.with_opacity(part.get());
            row().size(10.0, 10.0).background(color)
        }),
        ("takes more room", |part| {
            row().size(10.0, 10.0).height(move || part.get())
        }),
    ];
    for (what, other) in others {
        let (part, away) = (signal(0.0_f32), signal(0.0_f32));
        let mut scene = Scene::new();
        let page = column()
            .child(square().opacity(move || part.get()))
            .child(square().offset(move || [away.get(), 0.0]))
            .child(other(part));
        let root = Root::mount(&mut scene, || page);
        flush(&mut scene);
        animate(part, 1.0, 0.5);
        animate(away, 90.0, 0.5);

        assert!(!baking::bake(&mut scene), "{what}");
        assert!(animation::needs_frames() && tracks(&scene).is_empty());
        root.unmount(&mut scene);
        animation::reset();
    }
}

#[test]
fn a_color_that_fades_does_not_hold_back_what_moves() {
    let start = Instant::now();
    clock::set_override(Some(start));
    let (away, aside, lit) = (signal(0.0_f32), signal(0.0_f32), signal(1.0_f32));
    let mut scene = Scene::new();
    let card = || row().size(100.0, 40.0).background(RED);
    let fading = row().size(100.0, 40.0);
    let page = column()
        .fill()
        .child(card().offset(move || [away.get(), 0.0]))
        .child(card().offset(move || [aside.get(), 0.0]))
        .child(fading.background(move || Rgba::WHITE.with_opacity(lit.get())));
    mount(&mut scene, page, 400.0, 800.0, 1.0);
    let shade = |scene: &Scene| {
        let layers = scene.layers().iter();
        let mut styles = layers.flat_map(|layer| layer.quads.styles());
        let fading = styles.find(|style| style.fill.0[..3] == [255; 3]);
        fading.expect("the one that fades").fill.0[3]
    };
    animate(away, 200.0, 0.5);
    animate(aside, 20.0, 0.1);
    animate(lit, 0.0, 0.2);
    flush(&mut scene);

    assert!(baking::bake(&mut scene));
    let end = |(_, track): &(usize, Track)| track.start() + track.duration();
    let ends = |scene: &Scene| tracks(scene).iter().map(end).max();
    let sent = ends(&scene);
    assert!(sent.is_some());
    let mut shades = vec![shade(&scene)];
    for millis in [50, 150, 250] {
        assert!(animation::needs_frames(), "for the color, at {millis}");
        clock::set_override(Some(start + Duration::from_millis(millis)));
        animation::advance_frame(1.0);
        flush(&mut scene);
        assert!(!baking::bake(&mut scene), "it is on its way");
        shades.push(shade(&scene));
    }
    assert!(shades.is_sorted_by(|a, b| a > b), "{shades:?}");
    assert_eq!((shades[3], animation::needs_frames()), (0, false));
    assert_eq!(ends(&scene), sent, "the same track all along");
    clock::set_override(None);
}

#[test]
fn a_change_of_layout_takes_the_animation_back_from_where_it_is() {
    let away = signal(0.0_f32);
    let tall = signal(40.0_f32);
    let mut scene = Scene::new();
    let card = row()
        .size(100.0, 40.0)
        .height(move || tall.get())
        .background(RED)
        .offset(move || [away.get(), 0.0]);
    mount(&mut scene, column().fill().child(card), 400.0, 800.0, 1.0);
    animate(away, 200.0, 4.0);
    assert!(baking::bake(&mut scene));

    tall.set(60.0);
    flush(&mut scene);

    assert!(animation::needs_frames());
    let moved = |scene: &Scene| {
        scene
            .layers()
            .iter()
            .map(|l| l.offset()[0])
            .fold(0.0, f32::max)
    };
    assert!(moved(&scene) < 20.0, "not at its end: {}", moved(&scene));
    let tries = (0..4).find(|_| baking::bake(&mut scene));
    assert_eq!(tries, Some(2), "by itself again, once nothing else changes");
    assert_eq!(moved(&scene), 200.0);
}

#[test]
fn a_value_that_the_app_sets_while_a_track_plays_stays() {
    let away = signal(0.0_f32);
    let mut scene = Scene::new();
    let card = row().size(100.0, 40.0).background(RED);
    let card = card.offset(move || [away.get(), 0.0]);
    mount(&mut scene, column().fill().child(card), 400.0, 800.0, 1.0);
    animate(away, 200.0, 4.0);
    assert!(baking::bake(&mut scene));

    away.set(7.0);
    flush(&mut scene);
    animation::advance(0.1);
    flush(&mut scene);

    let places = scene.layers().iter().map(|layer| layer.offset()[0]);
    assert_eq!((away.get(), places.fold(0.0, f32::max)), (7.0, 7.0));
    assert!(!animation::needs_frames());
}

#[test]
fn a_spring_aimed_elsewhere_sets_off_from_where_the_track_was() {
    let start = clock::now();
    clock::set_override(Some(start));
    let away = signal(0.0_f32);
    let mut scene = Scene::new();
    let card = row()
        .size(100.0, 40.0)
        .background(RED)
        .offset(move || [away.get(), 0.0]);
    mount(&mut scene, column().fill().child(card), 400.0, 800.0, 1.0);
    spring(away, 200.0, Spring::new(3.0, 1.0));
    assert!(baking::bake(&mut scene));

    clock::set_override(Some(start + Duration::from_millis(40)));
    spring(away, 0.0, Spring::new(3.0, 1.0));
    let turned = away.get();
    assert!((2.0..150.0).contains(&turned), "on its way: {turned}");
    flush(&mut scene);
    let shown = scene
        .layers()
        .iter()
        .map(|l| l.offset()[0])
        .fold(0.0, f32::max);
    assert!((shown - turned).abs() <= 1.0, "{shown} for {turned}");
    clock::set_override(None);
}

#[test]
fn a_mover_that_left_is_not_moved_again() {
    let shown = signal(true);
    let away = signal(0.0_f32);
    let mut scene = Scene::new();
    let page = column().fill().child(show(
        move || shown.get(),
        move || {
            row()
                .size(100.0, 40.0)
                .background(RED)
                .offset(move || [away.get(), 0.0])
        },
    ));
    mount(&mut scene, page, 400.0, 800.0, 1.0);
    animate(away, 200.0, 0.2);
    assert!(baking::bake(&mut scene));

    shown.set(false);
    flush(&mut scene);
    shown.set(true);
    flush(&mut scene);
    baking::unbake();
    flush(&mut scene);

    while animation::advance(1.0 / 60.0) {}
    flush(&mut scene);
    let x = scene
        .layers()
        .iter()
        .map(|l| l.offset()[0])
        .fold(0.0, f32::max);
    assert_eq!(x, 200.0, "the one mounted since follows");
}

#[test]
fn what_leaves_with_its_animation_lets_the_others_be_played() {
    let (is_there, away) = (signal(true), signal(0.0_f32));
    let card = || row().size(100.0, 40.0).background(RED);
    let leaving = move || {
        let turn = signal(0.0_f32);
        repeat(turn, TAU, 1.0);
        card().rotation(turn)
    };
    let stays = card().offset(move || [away.get(), 0.0]);
    let page = column().fill().child(show(is_there, leaving)).child(stays);
    let mut scene = Scene::new();
    mount(&mut scene, page, 400.0, 800.0, 1.0);
    animate(away, 200.0, 0.2);

    is_there.set(false);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    assert_eq!(tracks(&scene).len(), 1);
}

#[test]
fn a_screen_that_slid_away_by_itself_is_unmounted_at_the_end() {
    let nav = Stack::new(Rgba::WHITE);
    let mut scene = Scene::new();
    mount(&mut scene, stack(nav, page), 400.0, 800.0, 1.0);
    nav.push(Rgba::BLACK);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let mounted = scene.order().len();
    nav.pop();
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let end = animation::next_wake().expect("on its way out");

    std::thread::sleep(end.saturating_duration_since(Instant::now()));
    animation::advance_frame(1.0);
    flush(&mut scene);

    assert!(scene.order().len() < mounted, "its layers are gone");
    assert!(!animation::has_baked() && !animation::needs_frames());
}

#[test]
#[ignore = "prints timings"]
fn time_sixty_cards_dealt() {
    let order = signal((0..60_u32).collect::<Vec<_>>());
    let card = |id: u32| {
        column()
            .size(66.0, 66.0)
            .shrink(0.0)
            .background(RED)
            .scale(move || 1.0)
            .animate_layout(Spring::new(2.5, 0.8))
            .transition(Transition::fade().scale(0.4))
            .child(text(id.to_string()))
    };
    let grid = row().wrap().each_value(move || order.get(), card);
    let mut scene = Scene::new();
    mount(&mut scene, column().fill().child(grid), 400.0, 800.0, 1.0);
    flush(&mut scene);
    let (mut laid, mut baked) = (Vec::new(), Vec::new());
    for turn in 1..200 {
        order.update(|order| order.rotate_left(turn % 7 + 1));
        let start = Instant::now();
        flush(&mut scene);
        laid.push(start.elapsed());
        let start = Instant::now();
        assert!(baking::bake(&mut scene));
        baked.push(start.elapsed());
        baking::unbake();
        animation::advance(5.0);
        flush(&mut scene);
    }
    laid.sort_unstable();
    baked.sort_unstable();
    println!("laid out in {:?}, baked in {:?}", laid[100], baked[100]);
}

#[test]
fn a_text_grown_by_baked_motion_is_drawn_for_its_size_once_it_is_over() {
    let grown = signal(1.0_f32);
    let mut scene = Scene::new();
    let label = column()
        .child(text("Hi").font_size(20.0))
        .scale(move || grown.get());
    mount(&mut scene, column().fill().child(label), 400.0, 800.0, 1.0);
    let tallest = |scene: &Scene| {
        let layers = scene.order().iter().map(|id| &scene[*id]);
        let styles = layers.flat_map(|layer| layer.glyphs.styles());
        styles.map(|style| style.atlas[3]).max().unwrap_or(0)
    };
    let before = tallest(&scene);

    animate(grown, 2.0, 0.2);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let end = animation::next_wake().expect("on its way");
    std::thread::sleep(end.saturating_duration_since(Instant::now()));
    animation::advance_frame(1.0);
    flush(&mut scene);
    if let Some(due) = wishes().sharpen_at {
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        flush(&mut scene);
    }

    let after = tallest(&scene);
    assert!(after >= 2 * before - 2, "{before} to {after} pixels");
}

#[test]
fn a_loop_is_played_for_as_long_as_the_app_sleeps() {
    let (x, start) = (signal(0.0), Instant::now());
    let mut scene = Scene::new();
    let shine = row().size(20.0, 20.0).background(RED);
    let root = column().child(shine.offset(move || [x.get(), 0.0]));
    mount(&mut scene, root, 400.0, 800.0, 1.0);
    clock::set_override(Some(start));
    repeat(x, 200.0, 0.8);
    flush(&mut scene);
    animation::advance(0.3);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let (layer, track) = tracks(&scene).remove(0);
    assert!(track.repeats());
    assert_eq!(track.places().len(), 97, "a turn and its end");
    let wake = animation::next_wake().expect("it goes on");
    assert!(wake - start > Duration::from_mins(10), "the app sleeps");

    for milliseconds in (0..4_000).chain(599_000..601_000) {
        let now = start + Duration::from_millis(milliseconds);
        let there = scene.layers()[layer].placement_at(now).offset[0];
        let turns = (0.3 + f64::from(milliseconds as u32) / 1_000.0) / 0.8;
        let expected = 200.0 * turns.fract() as f32;
        let is_starting = expected.min(200.0 - expected) < 0.1;
        let apart = (there - expected).abs();
        assert!(
            apart < 0.1 || is_starting,
            "{milliseconds}: {there} and {expected}"
        );
        assert!(
            !is_starting || there.min(200.0 - there) < 0.2,
            "{milliseconds}: {there}"
        );
    }
    let later = start + Duration::from_millis(600_100);
    clock::set_override(Some(later));
    baking::unbake();
    assert!((x.get() - 200.0 * 0.5).abs() < 0.1, "{}", x.get());
    clock::set_override(None);
}

#[test]
fn a_loop_is_sent_again_once_the_app_is_back_in_sight() {
    let angle = signal(0.0);
    let mut scene = Scene::new();
    let spinner = row().size(20.0, 20.0).background(RED);
    let root = column().child(spinner.rotation(move || angle.get()));
    mount(&mut scene, root, 400.0, 800.0, 1.0);
    repeat(angle, TAU, 0.8);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let (_, first) = tracks(&scene).remove(0);
    for (now, is_sent) in [
        (AppState::Inactive, false),
        (AppState::Hidden, false),
        (AppState::Inactive, true),
    ] {
        environment::set_app_state(&mut scene, now);
        flush(&mut scene);
        assert_eq!(baking::bake(&mut scene), is_sent, "{now:?}");
    }
    environment::reset_app_state();
    let (_, second) = tracks(&scene).remove(0);
    assert!(second.repeats() && !second.is_same(&first));
}

// The app wakes before the end of a piece, and has the time to put the next one in its place.
#[test]
fn a_loop_whose_turn_is_not_a_whole_number_of_steps_is_played_in_pieces() {
    let angle = signal(0.0);
    let mut scene = Scene::new();
    let spinner = row().size(20.0, 20.0).background(RED);
    let root = column().child(spinner.rotation(move || angle.get()));
    mount(&mut scene, root, 400.0, 800.0, 1.0);
    repeat(angle, TAU, 0.777);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let (layer, first) = tracks(&scene).remove(0);
    let end = |track: &Track| track.start() + track.duration();
    let wake = animation::next_wake().expect("the track ends");
    assert!(!first.repeats() && wake < end(&first));
    let expected = scene.layers()[layer].placement_at(wake);

    clock::set_override(Some(wake));
    animation::advance_frame(1.0 / 120.0);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let (_, second) = tracks(&scene).remove(0);
    clock::set_override(None);
    assert!(end(&second) > end(&first));
    assert!(near(&expected, &second.places()[0]));
}

fn bake_loops(seconds: [f32; 2]) -> (Vec<Track>, usize) {
    let (turns, reads) = (seconds.map(|_| signal(0.0_f32)), Rc::new(Cell::new(0)));
    let mut scene = Scene::new();
    let spinners = turns.map(|turn| {
        let reads = Rc::clone(&reads);
        let spinner = row().size(20.0, 20.0).background(RED);
        spinner.offset(move || {
            reads.set(reads.get() + 1);
            [turn.get(), 0.0]
        })
    });
    mount(&mut scene, column().children(spinners), 400.0, 800.0, 1.0);
    for (turn, seconds) in turns.into_iter().zip(seconds) {
        repeat(turn, 100.0, seconds);
    }
    flush(&mut scene);
    reads.set(0);
    assert!(baking::bake(&mut scene));
    let tracks = tracks(&scene).into_iter().map(|(_, track)| track);
    (tracks.collect(), reads.get())
}

#[test]
fn loops_are_worked_out_for_the_turn_that_they_have_in_common() {
    let seconds = [0.8, 1.2];
    let (tracks, reads) = bake_loops(seconds);
    assert_eq!(reads, 2 * (288 + 1), "96 and 144 steps, and the last one");
    let starts = [0.0, 0.8 / 1.2 * 100.0];
    for (track, start) in tracks.iter().zip(starts) {
        assert!(
            (track.places()[0].offset[0] - start).abs() < 0.02,
            "with the first loop"
        );
    }
    for (track, seconds) in tracks.iter().zip(seconds) {
        assert_eq!(track.places().len(), 289);
        for (step, place) in track.places().iter().enumerate() {
            let since_the_start = 0.8 + step as f32 / 120.0;
            let expected = 100.0 * (since_the_start / seconds).fract();
            let apart = (place.offset[0] - expected).abs();
            assert!(
                apart.min(100.0 - apart) < 0.02,
                "{step}: {expected} and {place:?}"
            );
        }
    }
}

#[test]
fn a_long_loop_alone_is_sent_once_with_steps_of_twice_the_length() {
    let turn = signal(0.0);
    let mut scene = Scene::new();
    let boat = row().size(20.0, 20.0).background(RED);
    let root = column().child(boat.offset(move || [turn.get(), 0.0]));
    mount(&mut scene, root, 400.0, 800.0, 1.0);
    let start = Instant::now();
    clock::set_override(Some(start));
    repeat(turn, 100.0, 8.0);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let (layer, track) = tracks(&scene).remove(0);
    assert!(track.repeats());
    assert_eq!(track.places().len(), 8 * 60 + 1);
    for seconds in [0.1, 3.3, 7.9, 9.0, 601.5] {
        let now = start + Duration::from_secs_f64(seconds);
        let there = scene.layers()[layer].placement_at(now).offset[0];
        let expected = (seconds / 8.0).fract() as f32 * 100.0;
        assert!((there - expected).abs() < 0.05, "{there} and {expected}");
    }
    clock::set_override(None);
}

#[test]
fn loops_that_never_meet_again_are_worked_out_to_the_end() {
    let (_, reads) = bake_loops([0.8, 0.777]);
    assert_eq!(reads, 2 * 600);
}

#[test]
fn a_loop_out_of_sight_needs_no_frame_and_keeps_its_time() {
    let angle = signal(0.0);
    let mut scene = Scene::new();
    let spinner = row().size(20.0, 20.0).shrink(0.0).background(RED);
    let root = scroll()
        .fill()
        .overscroll(false)
        .child(row().height(1_000.0).shrink(0.0))
        .child(spinner.rotation(move || angle.get()));
    mount(&mut scene, root, 400.0, 800.0, 1.0);
    let start = Instant::now();
    clock::set_override(Some(start));
    repeat(angle, TAU, 0.8);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    assert!(!animation::needs_frames() && !scene.is_playing());
    let wake = animation::next_wake().expect("it goes on");
    assert!(wake - start > Duration::from_mins(10), "the app sleeps");

    clock::set_override(Some(start + Duration::from_millis(200)));
    assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 300.0));
    flush(&mut scene);
    assert!((angle.get() - TAU / 4.0).abs() < 0.01, "{}", angle.get());
    assert!((0..60).any(|_| baking::bake(&mut scene)));
    assert!(scene.is_playing(), "it is seen now");
    clock::set_override(None);
}

#[test]
fn a_loop_is_drawn_when_any_of_what_it_carries_is_ever_in_sight() {
    let square = || row().size(20.0, 20.0).background(RED);
    let turn = signal(0.0);
    let far_child = square().absolute().top(-500.0);
    let turning_list = scroll().size(20.0, 20.0).child(square().height(90.0));
    let shown = show(|| true, move || row().size(20.0, 20.0).background(RED));
    let cases = [
        ("turns", square().rotation(move || turn.get()), false),
        ("fades", square().opacity(move || turn.get()), false),
        (
            "moves near",
            square().offset(move || [turn.get(), 0.0]),
            false,
        ),
        (
            "comes in",
            square().offset(move || [0.0, -600.0 * turn.get()]),
            true,
        ),
        (
            "carries a box in sight",
            row().child(far_child).offset(move || [turn.get(), 0.0]),
            true,
        ),
        (
            "carries a list and a region",
            column()
                .children([shown, turning_list])
                .rotation(move || turn.get()),
            false,
        ),
    ];
    for (what, moving, is_drawn) in cases {
        let mut scene = Scene::new();
        let below = row().absolute().top(900.0).child(moving);
        let root = Root::mount(&mut scene, || column().fill().child(below));
        repeat(turn, 1.0, 0.8);
        flush(&mut scene);
        assert!(baking::bake(&mut scene), "{what}");
        assert_eq!(scene.is_playing(), is_drawn, "{what}");
        root.unmount(&mut scene);
    }
}

#[test]
fn an_animation_out_of_sight_ends_on_time() {
    let (x, has_ended) = (signal(0.0), signal(false));
    let mut scene = Scene::new();
    let square = row().size(20.0, 20.0).background(RED);
    let moving = square.absolute().top(900.0).offset(move || [x.get(), 0.0]);
    mount(&mut scene, column().fill().child(moving), 400.0, 800.0, 1.0);
    let start = Instant::now();
    clock::set_override(Some(start));
    animation::spring_then(x, 100.0, None, Spring::default(), move || {
        has_ended.set(true);
    });
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    assert!(!scene.is_playing());
    let wake = animation::next_wake().expect("it ends");
    assert!(wake - start < Duration::from_secs(5));
    clock::set_override(Some(wake + Duration::from_millis(50)));
    animation::advance_frame(1.0 / 120.0);
    flush(&mut scene);
    clock::set_override(None);
    assert!(has_ended.get() && x.get() == 100.0);
}

#[test]
fn what_is_out_of_sight_all_the_way_is_where_the_others_are_at_its_end() {
    let by = signal(0.0_f32);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let far = row().size(50.0, 50.0).shrink(0.0).background(RED);
        let high = row().height(2_000.0).shrink(0.0);
        let page = scroll().fill().child(high).child(far.opacity(0.5));
        column().fill().offset(move || [by.get(), 0.0]).child(page)
    });
    animate(by, 100.0, 0.3);
    app.play(1.0);
    let layers = app.scene().layers().iter();
    let mut far = layers.filter(|layer| layer.quads.styles().iter().any(|it| it.fill == RED));
    let far = far.next().expect("a layer of its own");
    assert_eq!(far.placement().offset[0], 100.0);
    assert_eq!(testing::layer_out_of_its_scroll_view(app.scene()), None);
}

#[test]
fn an_animation_that_ends_is_baked_next_to_one_that_repeats() {
    let (angle, x) = (signal(0.0), signal(0.0));
    let mut scene = Scene::new();
    let square = || row().size(20.0, 20.0).background(RED);
    let root = column()
        .child(square().rotation(move || angle.get()))
        .child(square().offset(move || [x.get(), 0.0]));
    mount(&mut scene, root, 400.0, 800.0, 1.0);
    repeat(angle, TAU, 0.8);
    animate(x, 100.0, 0.05);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    assert_eq!(tracks(&scene).len(), 2);
    let track = &tracks(&scene)[1].1;
    let last = track.places().last().expect("places");
    assert_eq!(last.offset[0], 100.0);
}

//! Many small layers that each go their own way, as the cards of a grid do when it is shuffled.

use std::f32::consts::TAU;

use aratu_scene::{LayerId, Placement, QuadId, QuadStyle, Rect, Rgba, Track, Transform};

use crate::window::{REFRESH, TILE_PIXELS, Window};

const ACROSS: usize = 5;
const SIDE: f32 = 44.0;
const CARD_PIXELS: u64 = 44 * 44;
const STRIDE: f32 = 60.0;
const SPRING_STEPS: u32 = 90;
const SPRINGS_A_SECOND: f32 = 2.5;
const DAMPING: f32 = 0.8;

fn slot(at: usize) -> [f32; 2] {
    [at % ACROSS, at / ACROSS].map(|step| 12.0 + STRIDE * step as f32)
}

fn left_of_the_way(step: u32) -> f32 {
    let time = step as f32 * REFRESH.as_secs_f32() * TAU * SPRINGS_A_SECOND;
    let turn = (1.0 - DAMPING * DAMPING).sqrt();
    let (sin, cos) = (turn * time).sin_cos();
    if step == SPRING_STEPS {
        0.0
    } else {
        (-DAMPING * time).exp() * (cos + DAMPING / turn * sin)
    }
}

struct Card {
    layer: LayerId,
    parts: [(QuadId, Rect); 2],
}

fn add_cards(window: &mut Window, count: usize) -> Vec<Card> {
    window.add_page();
    let add = |at: usize| {
        let layer = window.scene.push_layer();
        let shade = 40 + (at * 37 % 160) as u8;
        let quads = &mut window.scene[layer].quads;
        let mut part = |rect: Rect, style| (quads.insert(rect, style), rect);
        let card = QuadStyle::fill(Rgba::rgb(shade, 90, 200)).radius(9.0);
        let card = part(Rect::new(0.0, 0.0, SIDE, SIDE), card);
        let mark = QuadStyle::fill(Rgba::WHITE);
        let parts = [card, part(Rect::new(12.0, 12.0, 20.0, 8.0), mark)];
        window.scene[layer].set_offset(slot(at));
        Card { layer, parts }
    };
    (0..count).map(add).collect()
}

fn spring(window: &mut Window, layer: LayerId, to: [f32; 2]) {
    let from = window.scene[layer].placement();
    let places = (0..=SPRING_STEPS).map(|step| {
        let left = left_of_the_way(step);
        let at = |axis: usize| (to[axis] + (from.offset[axis] - to[axis]) * left).round();
        Placement {
            offset: [at(0), at(1)],
            ..from
        }
    });
    let start = window.now + REFRESH;
    let track = Track::new(start, REFRESH, places.collect::<Vec<_>>());
    window.scene.play_track(layer, track);
}

fn play(window: &mut Window) -> Vec<u64> {
    let frames = 0..SPRING_STEPS + 4;
    frames.map(|_| window.frame().0.pixels).collect()
}

#[test]
fn cards_that_are_shuffled_are_drawn_once() {
    let mut window = Window::new();
    let cards = add_cards(&mut window, 40);
    window.frame();
    for (at, card) in cards.iter().enumerate() {
        spring(&mut window, card.layer, slot((at * 7 + 3) % cards.len()));
    }
    let drawn = play(&mut window);
    let all = cards.len() as u64 * CARD_PIXELS;
    assert!(drawn[0] < all * 11 / 10, "{} pixels for {all}", drawn[0]);
    assert_eq!(drawn[1..].iter().sum::<u64>(), 0, "{drawn:?}");
}

// The layout writes where the cards go in their layers, which set off from where they were.
#[test]
fn cards_that_the_layout_puts_elsewhere_are_drawn_once() {
    let mut window = Window::new();
    let cards = add_cards(&mut window, 40);
    window.frame();
    for (at, card) in cards.iter().enumerate() {
        let (from, to) = (slot(at), slot((at * 7 + 3) % cards.len()));
        let by = [to[0] - from[0], to[1] - from[1]];
        let layer = &mut window.scene[card.layer];
        for (quad, rect) in card.parts {
            (layer.quads).set_rect(quad, rect.at(rect.x + by[0], rect.y + by[1]));
        }
        layer.set_offset([from[0] - by[0], from[1] - by[1]]);
        spring(&mut window, card.layer, from);
    }
    let drawn = play(&mut window);
    let all = cards.len() as u64 * CARD_PIXELS;
    assert!(drawn[0] < all * 11 / 10, "{} pixels for {all}", drawn[0]);
    assert_eq!(drawn[1..].iter().sum::<u64>(), 0, "{drawn:?}");
}

#[test]
fn cards_that_all_move_by_as_much_go_together() {
    let mut window = Window::new();
    let cards = add_cards(&mut window, 40);
    window.frame();
    for (at, card) in cards.iter().enumerate().skip(ACROSS) {
        spring(&mut window, card.layer, slot(at - ACROSS));
    }
    for step in 0..SPRING_STEPS {
        let (work, _) = window.frame();
        assert_eq!(work.groups, 2, "the page and what moves, at step {step}");
    }
}

// The first ones leave past the edge of what they are seen in, as the pins of a map do.
#[test]
fn cards_that_leave_together_are_drawn_no_more() {
    const STEPS: usize = 40;
    let mut window = Window::new();
    let cards = add_cards(&mut window, 40);
    let clip = Rect::new(4.0, 0.0, 300.0, 512.0);
    for card in &cards {
        window.scene[card.layer].set_clip(Some(clip.into()));
    }
    window.frame();
    let mut drawn = Vec::new();
    for step in 1..=STEPS {
        for (at, card) in cards.iter().enumerate() {
            let [x, y] = slot(at);
            window.scene[card.layer].set_offset([x - 4.0 * step as f32, y]);
        }
        let (work, _) = window.frame();
        assert!(work.groups <= 2, "{} groups at step {step}", work.groups);
        drawn.push(work.pixels);
    }
    assert_eq!(drawn[2..], [0; STEPS - 2], "they are moved");
}

#[test]
fn a_card_that_moved_keeps_its_surface_until_the_app_rests() {
    let mut window = Window::new();
    let cards = add_cards(&mut window, 6);
    window.frame();
    spring(&mut window, cards[1].layer, slot(8));
    play(&mut window);
    for to in [9, 3, 8] {
        spring(&mut window, cards[1].layer, slot(to));
        let drawn = play(&mut window);
        assert_eq!(drawn.iter().sum::<u64>(), 0, "{drawn:?}");
    }
    assert!(window.tree.rest().unwrap(), "it is drawn with the others");
    assert_eq!(window.frame().0.groups, 1);
}

#[test]
fn there_are_never_more_surfaces_than_a_system_can_move() {
    let mut window = Window::new();
    let cards = add_cards(&mut window, 300);
    window.frame();
    for (at, card) in cards.iter().enumerate() {
        spring(&mut window, card.layer, slot((at * 7 + 3) % 40));
    }
    for _ in 0..4 {
        let (work, _) = window.frame();
        assert!(work.groups <= 101, "{}", work.groups);
    }
}

fn sized(at: usize, scale: f32, opacity: f32) -> Placement {
    let offset = slot(at);
    let center = offset.map(|side| side + SIDE / 2.0);
    Placement {
        offset,
        transform: Transform::around(center, scale, 0.0),
        opacity,
        ..Placement::default()
    }
}

fn play_from(window: &mut Window, layer: LayerId, from: Placement, to: Placement) -> Vec<u64> {
    let at = |step: u32| {
        let left = 1.0 - step as f32 / SPRING_STEPS as f32;
        let mix = |from: f32, to: f32| to + (from - to) * left;
        let scale = mix(from.transform.scale(), to.transform.scale());
        let center = from.offset.map(|side| side + SIDE / 2.0);
        Placement {
            transform: Transform::around(center, scale, 0.0),
            opacity: mix(from.opacity, to.opacity),
            ..to
        }
    };
    let places: Vec<_> = (0..=SPRING_STEPS).map(at).collect();
    let track = Track::new(window.now + REFRESH, REFRESH, places);
    window.scene.play_track(layer, track);
    play(window)
}

fn window_that_scales(count: usize) -> (Window, Vec<Card>) {
    let mut window = Window::new();
    window.tree.compositor_mut().can_scale = true;
    let cards = add_cards(&mut window, count);
    (window, cards)
}

#[test]
fn a_card_that_comes_growing_is_drawn_once() {
    let (mut window, cards) = window_that_scales(9);
    let layer = cards[8].layer;
    let (away, here) = (sized(8, 0.4, 0.0), sized(8, 1.0, 1.0));
    window.scene[layer].place(away);
    window.frame();
    let drawn = play_from(&mut window, layer, away, here);
    assert_eq!(drawn.iter().sum::<u64>(), CARD_PIXELS, "{drawn:?}");
    window.expect_the_scene();
}

#[test]
fn a_card_that_leaves_shrinking_is_drawn_as_it_sets_off() {
    for (scale, opacity) in [(0.4, 0.0), (0.0, 1.0)] {
        let (mut window, cards) = window_that_scales(9);
        let layer = cards[8].layer;
        window.frame();
        let (here, away) = (sized(8, 1.0, 1.0), sized(8, scale, opacity));
        let drawn = play_from(&mut window, layer, here, away);
        let first = drawn.iter().position(|pixels| *pixels > 0);
        let first = first.expect("it gets a surface of its own");
        assert_eq!(
            drawn[first],
            CARD_PIXELS + TILE_PIXELS,
            "and what was under it"
        );
        assert_eq!(drawn[first + 1..].iter().sum::<u64>(), 0, "{drawn:?}");
        assert_eq!(window.frame().0.groups, 1);
    }
}

#[test]
fn a_card_that_is_pressed_and_let_go_is_drawn_once() {
    let (mut window, cards) = window_that_scales(9);
    let layer = cards[8].layer;
    window.frame();
    let (at_rest, pressed) = (sized(8, 1.0, 1.0), sized(8, 0.94, 1.0));
    play_from(&mut window, layer, at_rest, pressed);
    let let_go = play_from(&mut window, layer, pressed, at_rest);
    assert_eq!(let_go.iter().sum::<u64>(), 0, "{let_go:?}");
    window.expect_the_scene();
}

#[test]
fn the_edges_of_a_card_that_grows_stay_on_the_nearest_pixels() {
    let (mut window, cards) = window_that_scales(9);
    let layer = cards[7].layer;
    window.frame();
    let track = Track::new(
        window.now + REFRESH,
        REFRESH * 60,
        [sized(7, 0.5, 1.0), sized(7, 1.0, 1.0)],
    );
    window.scene.play_track(layer, track.clone());
    let mut before = 0;
    for _ in 0..58 {
        window.frame();
        let place = track.at(window.now);
        let exact = place
            .transform
            .bounds(Rect::new(place.offset[0], place.offset[1], SIDE, SIDE));
        let scaled = |place: &&aratu_surfaces::GroupPlace| place.scale != [1.0; 2];
        let shown = window.tree.compositor().places().find(scaled);
        let shown = shown.expect("a group that is scaled");
        let width = (SIDE * shown.scale[0]).round() as i32;
        assert!((shown.position[0] as f32 - exact.x).abs() <= 0.51);
        assert!((shown.position[0] as f32 + width as f32 - exact.x - exact.w).abs() <= 0.51);
        assert!(width >= before, "it never shrinks on the way");
        before = width;
    }
}

#[test]
fn a_card_that_gets_flatter_and_taller_is_never_shown_larger_than_drawn() {
    let (mut window, cards) = window_that_scales(9);
    window.frame();
    let center = slot(8).map(|side| side + SIDE / 2.0);
    let [wide, tall] = [[1.0, 0.5], [0.5, 1.0]].map(|by| Placement {
        transform: Transform::around_axes(center, by, 0.0),
        ..sized(8, 1.0, 1.0)
    });
    let track = Track::new(window.now + REFRESH, REFRESH * 30, [wide, tall]);
    window.scene.play_track(cards[8].layer, track);
    for _ in 0..30 {
        window.frame();
        let places = window.tree.compositor().places();
        let largest = places.flat_map(|place| place.scale).fold(0.0, f32::max);
        assert!(largest <= 1.0, "{largest}");
    }
}

#[test]
fn what_is_in_a_card_grows_with_it() {
    let (mut window, cards) = window_that_scales(9);
    let badge = window.scene.push_layer();
    let red = QuadStyle::fill(Rgba::rgb(220, 0, 0));
    (window.scene[badge].quads).insert(Rect::new(30.0, 4.0, 10.0, 10.0), red);
    let last = cards[8].layer;
    window.frame();
    let track = Track::new(
        window.now + REFRESH,
        REFRESH * 30,
        [sized(8, 0.5, 1.0), sized(8, 1.0, 1.0)],
    );
    for layer in [last, badge] {
        window.scene.play_track(layer, track.clone());
    }
    window.frame();
    for _ in 0..28 {
        let (work, _) = window.frame();
        assert_eq!((work.pixels, work.groups), (0, 2));
    }
}

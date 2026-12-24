//! Many small layers that each go their own way, as the cards of a grid do when it is shuffled.

use std::f32::consts::TAU;

use aratu_scene::{LayerId, Placement, QuadId, QuadStyle, Rect, Rgba, Track};

use crate::window::{REFRESH, Window};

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
    let Ok(()) = window.tree.rest();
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

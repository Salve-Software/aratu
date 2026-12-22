//! The runs that boxes are drawn in, by the shader each of them goes to.

use std::ops::Range;

use aratu_render::{Look, Looks, Start, Viewport};
use aratu_scene::{PAGE_SLOTS, Placement, QuadId, QuadStyle, Rect, Rgba, Store, Transform};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);
const EVERYTHING: Rect = Rect::new(-1e6, -1e6, 2e6, 2e6);
const VIEWPORT: Viewport = Viewport {
    width: 1_000,
    height: 2_000,
    scale: 1.0,
};

const PLAIN: QuadStyle = QuadStyle::fill(RED);
/// A fill that hides nothing.
const GLASS: QuadStyle = QuadStyle::fill(Rgba::new(255, 0, 0, 128));
const RICH: QuadStyle = PLAIN.border(1.0, Rgba::BLACK);
const SHADOW: QuadStyle = QuadStyle::shadow(RED, 4.0);

/// The runs with nothing left out, as of a layer that is seen through.
fn runs(looks: &Looks, sight: Rect) -> Vec<(Look, Range<u32>)> {
    let faded = Placement {
        opacity: 0.5,
        ..Default::default()
    };
    let mut runs = Vec::new();
    looks.runs(0, sight, &faded, |look, ahead, slots| {
        assert_eq!(ahead, 0, "nothing is hidden by what is seen through");
        runs.push((look, slots));
    });
    runs
}

/// The runs of a layer that is whole, with how far ahead is what hides part of each box.
fn cut_runs(boxes: &Store<QuadStyle>) -> Vec<(Look, u32, Range<u32>)> {
    let mut looks = Looks::default();
    looks.sync(boxes, VIEWPORT);
    let mut runs = Vec::new();
    let draw = |look, ahead, slots| runs.push((look, ahead, slots));
    looks.runs(0, EVERYTHING, &Placement::default(), draw);
    runs
}

fn runs_of(boxes: &Store<QuadStyle>) -> Vec<(Look, Range<u32>)> {
    let mut looks = Looks::default();
    looks.sync(boxes, VIEWPORT);
    runs(&looks, EVERYTHING)
}

fn square(side: f32) -> Rect {
    Rect::new(0.0, 0.0, side, side)
}

struct Random(u32);

impl Random {
    fn below(&mut self, end: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % end
    }

    fn style(&mut self) -> QuadStyle {
        match self.below(8) {
            0 => RICH,
            1 => SHADOW,
            2 => QuadStyle::fill(Rgba::TRANSPARENT),
            _ => PLAIN,
        }
    }

    fn rect(&mut self) -> Rect {
        let side = [0.0, 10.0, 40.0, 200.0, 900.0][self.below(5) as usize];
        let [x, y] = [0, 1].map(|_| self.below(3_000) as f32);
        Rect::new(x, y, side, side)
    }
}

#[test]
fn boxes_with_only_a_fill_are_one_run() {
    let mut boxes = Store::default();
    for side in 1..=1_000 {
        boxes.insert(square(side as f32), GLASS.radius(8.0));
    }
    assert_eq!(runs_of(&boxes), [(Look::Plain, 0..1_000)]);
    assert_eq!(cut_runs(&boxes), [(Look::Plain, 0, 0..1_000)]);
}

#[test]
fn runs_start_from_the_slot_asked_for() {
    let mut boxes = Store::default();
    for _ in 0..200 {
        boxes.insert(square(1_000.0), GLASS);
    }
    boxes.insert(square(1_000.0), SHADOW);
    let mut looks = Looks::default();
    looks.sync(&boxes, VIEWPORT);
    let from = |slot: u32| {
        let mut runs = Vec::new();
        let place = Placement {
            opacity: 0.5,
            ..Default::default()
        };
        let draw = |look, _, slots| runs.push((look, slots));
        looks.runs(slot, EVERYTHING, &place, draw);
        runs
    };
    let shadow = (Look::Whole, 200..201);
    assert_eq!(from(70), [(Look::Plain, 70..200), shadow.clone()]);
    assert_eq!(from(200), [shadow]);
    assert_eq!(from(201), []);
}

#[test]
fn a_large_box_has_its_own_shader_and_a_small_one_that_of_its_neighbours() {
    let mut boxes = Store::default();
    for style in [PLAIN, SHADOW, PLAIN] {
        boxes.insert(square(1_000.0), style);
    }
    for style in [RICH, SHADOW, RICH] {
        boxes.insert(square(8.0), style);
    }
    let runs = runs_of(&boxes);
    assert_eq!(
        runs,
        [
            (Look::Plain, 0..1),
            (Look::Whole, 1..2),
            (Look::Plain, 2..3),
            (Look::Whole, 3..6),
        ]
    );
}

#[test]
fn what_paints_nothing_is_never_a_reason_to_change() {
    let mut boxes = Store::default();
    boxes.insert(square(1_000.0), GLASS);
    boxes.insert(square(1_000.0), GLASS.border(0.0, Rgba::BLACK));
    let gone = boxes.insert(square(1_000.0), SHADOW);
    boxes.insert(square(1_000.0), QuadStyle::shadow(Rgba::TRANSPARENT, 9.0));
    boxes.remove(gone);
    assert_eq!(runs_of(&boxes), [(Look::Plain, 0..4)]);
}

#[test]
fn a_page_with_nothing_in_sight_is_left_out() {
    let mut boxes = Store::default();
    for at in 0..PAGE_SLOTS * 10 {
        let row = (at / PAGE_SLOTS) as f32;
        boxes.insert(Rect::new(0.0, row * 100.0, 50.0, 50.0), PLAIN);
    }
    let shaded = boxes.insert(Rect::new(0.0, 1_000.0, 50.0, 50.0), SHADOW);
    let mut looks = Looks::default();
    looks.sync(&boxes, VIEWPORT);

    let page = PAGE_SLOTS as u32;
    let seen = |ys: Range<f32>| runs(&looks, Rect::new(0.0, ys.start, 50.0, ys.end - ys.start));
    assert_eq!(seen(200.0..300.0), [(Look::Plain, 2 * page..3 * page)]);
    assert_eq!(seen(220.0..320.0), [(Look::Plain, 2 * page..4 * page)]);
    assert_eq!(seen(-100.0..0.0), []);
    assert_eq!(seen(950.0..994.0), []);
    let shadow = [(Look::Whole, 10 * page..10 * page + 1)];
    assert_eq!(seen(950.0..995.0), shadow, "a shadow starts before its box");

    boxes.remove(shaded);
    looks.sync(&boxes, VIEWPORT);
    assert_eq!(runs(&looks, Rect::new(0.0, 950.0, 50.0, 100.0)), []);
}

#[test]
fn runs_go_over_every_box_in_order_with_a_shader_that_draws_it() {
    for seed in 1..=50 {
        let mut random = Random(seed);
        let mut boxes = Store::default();
        for _ in 0..random.below(500) {
            boxes.insert(random.rect(), random.style());
        }
        let runs = cut_runs(&boxes);
        let mut end = 0;
        for (_, ahead, slots) in &runs {
            assert!(slots.start >= end && !slots.is_empty(), "{runs:?}");
            end = slots.end;
            let last = (slots.end + ahead) as usize;
            assert!(last <= boxes.slots(), "seed {seed}: past the end");
        }
        for (slot, (rect, style)) in boxes.rects().iter().zip(boxes.styles()).enumerate() {
            if rect.w <= 0.0 || style.is_transparent() {
                continue;
            }
            let mut around = runs.iter();
            let found = around.find(|(.., slots)| slots.contains(&(slot as u32)));
            let is_drawn = found.is_some_and(|(look, ..)| match look {
                Look::Plain => style.is_plain(),
                Look::Rich => !style.is_shadow(),
                Look::Whole => true,
            });
            assert!(is_drawn, "seed {seed}: {style:?} in {found:?}");
        }
    }
}

#[test]
fn a_box_in_another_leaves_out_of_it_what_it_hides() {
    let mut boxes = Store::default();
    for level in 0..100 {
        let [at, side] = [level as f32, 1_000.0 - 2.0 * level as f32];
        boxes.insert(Rect::new(at, at, side, side), PLAIN);
        boxes.insert(Rect::new(at, at, 1.0, side), GLASS);
    }
    assert_eq!(
        cut_runs(&boxes),
        [(Look::Rich, 2, 0..197), (Look::Plain, 0, 197..200)],
        "past the pages, as far as there is a box ahead"
    );
    assert_eq!(
        runs_of(&boxes),
        [(Look::Rich, 0..197), (Look::Plain, 197..200)]
    );
}

#[test]
fn a_shadow_leaves_out_what_is_under_its_box() {
    let mut boxes = Store::default();
    for row in 0..2 {
        let card = Rect::new(0.0, row as f32 * 500.0, 900.0, 400.0);
        boxes.insert(card, SHADOW.radius(16.0));
        boxes.insert(card, PLAIN.radius(16.0));
    }
    let runs = [
        (Look::Whole, 1, 0..1),
        (Look::Plain, 0, 1..2),
        (Look::Whole, 1, 2..3),
        (Look::Plain, 0, 3..4),
    ];
    assert_eq!(cut_runs(&boxes), runs);
}

#[test]
fn a_box_that_hides_little_or_that_shows_what_is_under_leaves_nothing_out() {
    let page = Rect::new(0.0, 0.0, 1_000.0, 2_000.0);
    let covers: [(Rect, QuadStyle); 4] = [
        (page, GLASS),
        (page, QuadStyle::shadow(RED, 0.0)),
        (Rect::new(10.0, 10.0, 100.0, 100.0), PLAIN),
        (Rect::new(0.0, 3_000.0, 1_000.0, 2_000.0), PLAIN),
    ];
    for (cover, style) in covers {
        let mut boxes = Store::default();
        boxes.insert(page, GLASS);
        boxes.insert(cover, style);
        let left_out = cut_runs(&boxes).iter().any(|(_, ahead, _)| *ahead > 0);
        assert!(!left_out, "{cover:?} {style:?}");
    }
    let turned = Placement {
        transform: Transform::around([0.0, 0.0], 1.0, 0.1),
        ..Default::default()
    };
    let mut boxes = Store::default();
    boxes.insert(page, PLAIN);
    boxes.insert(page, PLAIN);
    let mut looks = Looks::default();
    looks.sync(&boxes, VIEWPORT);
    looks.runs(0, EVERYTHING, &turned, |_, ahead, _| assert_eq!(ahead, 0));
}

#[test]
fn runs_follow_changes_as_if_found_anew() {
    for seed in 1..=20 {
        let mut random = Random(seed);
        let mut boxes = Store::default();
        let mut looks = Looks::default();
        let mut ids: Vec<QuadId> = Vec::new();
        for round in 0..100 {
            for _ in 0..random.below(20) {
                let at = random.below(ids.len().max(1) as u32) as usize;
                match (random.below(4), ids.get(at).copied()) {
                    (1, Some(id)) => assert!(boxes.set_rect(id, random.rect())),
                    (2, Some(id)) => assert!(boxes.set_style(id, random.style())),
                    (3, Some(id)) => {
                        boxes.remove(id);
                        ids.swap_remove(at);
                    }
                    _ => ids.push(boxes.insert(random.rect(), random.style())),
                }
            }
            looks.sync(&boxes, VIEWPORT);
            boxes.flush_rects(|_, _| {});
            boxes.flush_styles(|_, _| {});
            let followed = runs(&looks, EVERYTHING);
            boxes.invalidate();
            assert_eq!(followed, runs_of(&boxes), "seed {seed}, round {round}");
            boxes.flush_rects(|_, _| {});
            boxes.flush_styles(|_, _| {});
        }
    }
}

/// Where a frame starts with these boxes, each in a layer of its own at some place.
fn start(layers: &[(Rect, QuadStyle, Placement)]) -> Start {
    let layers: Vec<_> = layers
        .iter()
        .map(|(rect, style, place)| {
            let mut boxes = Store::default();
            boxes.insert(square(10.0), PLAIN);
            boxes.insert(*rect, *style);
            let mut looks = Looks::default();
            looks.sync(&boxes, VIEWPORT);
            (looks, place)
        })
        .collect();
    let layers = layers.iter().map(|(looks, place)| (looks, *place));
    Start::find(VIEWPORT, Rgba::WHITE, layers)
}

#[test]
fn a_frame_starts_after_the_last_box_over_all_of_it() {
    let whole = Rect::new(0.0, 0.0, 1_000.0, 2_000.0);
    let (red, blue) = (QuadStyle::fill(RED), QuadStyle::fill(BLUE));
    let still = Placement::default();
    let found = start(&[(whole, red, still), (whole, blue, still)]);
    assert_eq!((found.layer, found.clear), (1, BLUE));
    assert_eq!((found.slot(1), found.slot(2)), (2, 0));

    let moved = |x: f32, y: f32| Placement {
        offset: [x, y],
        ..Default::default()
    };
    let faded = Placement {
        opacity: 0.99,
        ..Default::default()
    };
    let cut = Placement {
        clip: Some(Rect::new(0.0, 100.0, 1_000.0, 1_900.0)),
        ..Default::default()
    };
    let turned = Placement {
        transform: Transform::around([500.0, 1_000.0], 1.0, 0.01),
        ..Default::default()
    };
    let shrunk = Placement {
        transform: Transform::around([500.0, 1_000.0], 0.9, 0.0),
        ..Default::default()
    };
    for place in [
        moved(0.0, -1.0),
        moved(0.5, 0.0),
        faded,
        cut,
        turned,
        shrunk,
    ] {
        let found = start(&[(whole, red, still), (whole, blue, place)]);
        assert_eq!((found.layer, found.clear), (0, RED), "{place:?}");
    }
    let tall = Rect::new(-10.0, 300.0, 1_100.0, 9_000.0);
    let found = start(&[(whole, red, still), (tall, blue, moved(0.0, -400.0))]);
    assert_eq!(
        (found.layer, found.clear),
        (1, BLUE),
        "scrolled over all of it"
    );
    for style in [
        blue.radius(4.0),
        RICH,
        SHADOW,
        QuadStyle::fill(Rgba::new(0, 0, 0, 254)),
    ] {
        let found = start(&[(whole, style, still)]);
        assert_eq!(
            (found.layer, found.slot(0), found.clear),
            (0, 0, Rgba::WHITE)
        );
    }
}

#[test]
fn a_box_over_all_of_it_is_forgotten_when_it_changes() {
    let whole = Rect::new(0.0, 0.0, 1_000.0, 2_000.0);
    let place = Placement::default();
    let mut boxes = Store::default();
    let ids = [RED, BLUE].map(|color| boxes.insert(whole, QuadStyle::fill(color)));
    let mut looks = Looks::default();
    let mut clear = |boxes: &mut Store<QuadStyle>| {
        looks.sync(boxes, VIEWPORT);
        boxes.flush_rects(|_, _| {});
        boxes.flush_styles(|_, _| {});
        Start::find(VIEWPORT, Rgba::WHITE, [(&looks, &place)].into_iter()).clear
    };
    assert_eq!(clear(&mut boxes), BLUE);
    boxes.set_rect(ids[1], square(100.0));
    assert_eq!(clear(&mut boxes), RED);
    boxes.set_style(ids[0], QuadStyle::fill(BLUE));
    assert_eq!(clear(&mut boxes), BLUE);
    boxes.remove(ids[0]);
    assert_eq!(clear(&mut boxes), Rgba::WHITE);
}

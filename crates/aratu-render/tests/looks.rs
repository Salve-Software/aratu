//! The runs that boxes are drawn in, by the shader each of them goes to.

use std::ops::Range;

use aratu_render::{Look, Looks};
use aratu_scene::{PAGE_SLOTS, QuadId, QuadStyle, Rect, Rgba, Store};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const EVERYTHING: Rect = Rect::new(-1e6, -1e6, 2e6, 2e6);

const PLAIN: QuadStyle = QuadStyle::fill(RED);
const RICH: QuadStyle = PLAIN.border(1.0, Rgba::BLACK);
const SHADOW: QuadStyle = QuadStyle::shadow(RED, 4.0);

fn runs(looks: &Looks, sight: Rect) -> Vec<(Look, Range<u32>)> {
    let mut runs = Vec::new();
    looks.runs(sight, |look, slots| runs.push((look, slots)));
    runs
}

fn runs_of(boxes: &Store<QuadStyle>) -> Vec<(Look, Range<u32>)> {
    let mut looks = Looks::default();
    looks.sync(boxes, 1.0);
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
        boxes.insert(square(side as f32), PLAIN.radius(8.0));
    }
    assert_eq!(runs_of(&boxes), [(Look::Plain, 0..1_000)]);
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
    boxes.insert(square(1_000.0), PLAIN);
    boxes.insert(square(1_000.0), PLAIN.border(0.0, Rgba::BLACK));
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
    looks.sync(&boxes, 1.0);

    let page = PAGE_SLOTS as u32;
    let seen = |ys: Range<f32>| runs(&looks, Rect::new(0.0, ys.start, 50.0, ys.end - ys.start));
    assert_eq!(seen(200.0..300.0), [(Look::Plain, 2 * page..3 * page)]);
    assert_eq!(seen(220.0..320.0), [(Look::Plain, 2 * page..4 * page)]);
    assert_eq!(seen(-100.0..0.0), []);
    assert_eq!(seen(950.0..994.0), []);
    let shadow = [(Look::Whole, 10 * page..10 * page + 1)];
    assert_eq!(seen(950.0..995.0), shadow, "a shadow starts before its box");

    boxes.remove(shaded);
    looks.sync(&boxes, 1.0);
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
        let runs = runs_of(&boxes);
        let mut end = 0;
        for (_, slots) in &runs {
            assert!(slots.start >= end && !slots.is_empty(), "{runs:?}");
            end = slots.end;
        }
        for (slot, (rect, style)) in boxes.rects().iter().zip(boxes.styles()).enumerate() {
            if rect.w <= 0.0 || style.is_clear() {
                continue;
            }
            let found = runs
                .iter()
                .find(|(_, slots)| slots.contains(&(slot as u32)));
            let is_drawn = found.is_some_and(|(look, _)| match look {
                Look::Plain => style.is_plain(),
                Look::Rich => !style.is_shadow(),
                Look::Whole => true,
            });
            assert!(is_drawn, "seed {seed}: {style:?} in {found:?}");
        }
    }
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
            looks.sync(&boxes, 1.0);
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

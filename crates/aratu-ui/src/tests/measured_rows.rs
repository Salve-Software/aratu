//! Rows that are measured stand one after the other and fill the view, whatever changes in them, in the
//! list and around it.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use aratu_scene::{Rect, Scene};

use super::marks::{Look, shown};
use super::seeds;
use crate::host::{baking, environment, flush, mounting, testing};
use crate::{
    Element, Rgba, Signal, Spring, Transition, animation, column, fling, measured_list, mount, row,
    signal, text,
};

const COLORS: [Rgba; 3] = [
    Rgba::rgb(255, 0, 0),
    Rgba::rgb(0, 160, 0),
    Rgba::rgb(0, 0, 255),
];
const TALL: f32 = 260.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Item {
    id: u32,
    words: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct Page {
    items: Vec<Item>,
    width: f32,
    scale: f32,
    letters: f32,
    gap: f32,
    at: f64,
    sticks_to_end: bool,
    moves: bool,
}

struct Seen {
    heights: HashMap<u32, f32>,
    looks: Vec<Look>,
    at: f64,
}

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }

    fn item(&mut self, id: u32) -> Item {
        let words = self.pick(&[0, 1, 3, 9, 20, 60]);
        Item { id, words }
    }
}

fn card(item: impl Fn() -> Item + Copy + 'static) -> Element {
    let words = move || vec!["crab"; item().words].join(" ");
    let mark = row().size(6.0, 6.0).background(Rgba::BLACK);
    column()
        .padding(3.0)
        .background(move || COLORS[item().id as usize % 3])
        .child(text(words).font_size(11.0))
        .child(mark.hidden(move || item().id.is_multiple_of(4)))
}

fn list(page: Signal<Page>, position: Signal<f64>) -> Element {
    let none = Item { id: 0, words: 0 };
    let item = move |at: usize| page.with(|page| page.items.get(at).copied().unwrap_or(none));
    let (sticks_to_end, moves) = page.with(|page| (page.sticks_to_end, page.moves));
    let line = move |at: Signal<usize>| {
        let card = card(move || item(at.get()));
        if moves {
            let leaves = Transition::fade().height_fraction(0.0);
            card.animate_layout(Spring::default()).transition(leaves)
        } else {
            card
        }
    };
    let list = measured_list(move || page.with(|page| page.items.len()), 20.0, line)
        .keys(move |at| item(at).id)
        .gap(move || page.get().gap)
        .width(move || page.get().width)
        .height(TALL)
        .position(position);
    if sticks_to_end {
        list.stick_to_end()
    } else {
        list
    }
}

fn flush(scene: &mut Scene, scale: f32) {
    flush::flush(scene, 400.0, 400.0, scale);
}

fn come_to_rest(scene: &mut Scene, scale: f32) {
    baking::unbake();
    flush(scene, scale);
    for _ in 0..200 {
        if !animation::needs_frames() && !testing::is_behind() {
            return;
        }
        animation::advance_by(0.25);
        flush(scene, scale);
    }
    panic!("it never rests");
}

fn see_all(scene: &mut Scene, position: Signal<f64>, page: &Page) -> f64 {
    let mut before = f64::NEG_INFINITY;
    position.set(0.0);
    come_to_rest(scene, page.scale);
    while position.get_untracked() > before {
        before = position.get_untracked();
        position.set(before + f64::from(TALL) / 2.0);
        come_to_rest(scene, page.scale);
    }
    position.set(page.at);
    come_to_rest(scene, page.scale);
    position.get_untracked()
}

fn mount_all(pages: &Receiver<Page>, seen: &Sender<Seen>) {
    for page in pages {
        mounting::reset();
        animation::reset();
        environment::set_text_scale(page.letters);
        let mut scene = Scene::new();
        let of_items = page.items.iter().map(|item| {
            let (item, size) = (*item, signal([0.0; 2]));
            (item.id, size, card(move || item).shrink(0.0).measure(size))
        });
        let mut sizes = Vec::new();
        let all = of_items.fold(column().width(page.width), |all, (id, size, card)| {
            sizes.push((id, size));
            all.child(card)
        });
        mount(&mut scene, all, 400.0, 400.0, page.scale);
        flush(&mut scene, page.scale);
        let heights = sizes
            .iter()
            .map(|(id, size)| (*id, size.get_untracked()[1]));
        let heights = heights.collect();

        mounting::reset();
        let (position, mut scene) = (signal(0.0), Scene::new());
        let list = list(signal(page.clone()), position);
        mount(&mut scene, list, 400.0, 400.0, page.scale);
        let at = see_all(&mut scene, position, &page);
        let looks = shown(&scene);
        if seen.send(Seen { heights, looks, at }).is_err() {
            break;
        }
    }
}

fn change(page: &mut Page, random: &mut Random, next: &mut u32) -> &'static str {
    let count = page.items.len() as u32;
    let at = random.below(count.max(1)) as usize;
    match random.below(12) {
        0..=2 => {
            *next += 1;
            let new = random.item(*next);
            page.items.insert(at, new);
            "insert"
        }
        3 if count > 0 => {
            page.items.remove(at);
            "remove"
        }
        4 if count > 0 => {
            page.items.rotate_left(at);
            "rotate"
        }
        5 if count > 0 => {
            page.items.truncate(at);
            "truncate"
        }
        6 | 7 if count > 0 => {
            page.items[at].words = random.item(0).words;
            "write"
        }
        8 => {
            page.width = random.pick(&[120.0, 200.0, 333.0]);
            "width"
        }
        9 => {
            page.letters = random.pick(&[1.0, 1.5, 2.0]);
            environment::set_text_scale(page.letters);
            "letters"
        }
        10 => {
            page.scale = random.pick(&[1.0, 2.0, 2.625, 3.0]);
            page.gap = random.pick(&[0.0, 4.0, 7.5]);
            "scale and gap"
        }
        _ => {
            for _ in 0..random.pick(&[3, 12]) {
                *next += 1;
                page.items.push(random.item(*next));
            }
            "more"
        }
    }
}

fn expect_rows_in_a_line(page: &Page, seen: &Seen, when: &str) {
    let rows = testing::rows_in_sight();
    let view = Rect::new(0.0, 0.0, page.width, TALL);
    let Some(((first, top), (last, bottom))) = rows.first().zip(rows.last()) else {
        assert!(page.items.is_empty(), "{when}: no rows, {page:?}");
        return;
    };
    let pixel = 1.01 / page.scale;
    for pair in rows.windows(2) {
        let [(one, above), (next, below)] = pair else {
            continue;
        };
        let apart = below.y - above.y - above.h;
        let is_next = next - one == 1 && (apart - page.gap).abs() <= pixel;
        assert!(is_next, "{when}: {pair:?} with a gap of {}", page.gap);
    }
    for (index, frame) in &rows {
        let height = seen.heights[&page.items[*index].id];
        let is_whole = (frame.h - height.max(1.0)).abs() <= pixel;
        assert!(
            is_whole,
            "{when}: row {index} in {frame:?} and not {height}"
        );
    }
    let room = page.gap + pixel;
    let is_filled = (*first == 0 || top.y <= view.y + room)
        && (*last + 1 == page.items.len() || bottom.y + bottom.h >= view.h - room);
    assert!(is_filled, "{when}: {rows:?} of {}", page.items.len());
}

fn compare(seed: u32, rounds: u32, pages: &Sender<Page>, seen: &Receiver<Seen>) {
    let (mut random, mut next) = (Random(seed), 9);
    mounting::reset();
    animation::reset();
    environment::set_text_scale(1.0);
    let mut now = Page {
        items: (1..=9).map(|id| random.item(id)).collect(),
        width: 200.0,
        scale: 2.0,
        letters: 1.0,
        gap: 0.0,
        at: 0.0,
        sticks_to_end: seed.is_multiple_of(3),
        moves: seed.is_multiple_of(2),
    };
    let (page, position, mut scene) = (signal(now.clone()), signal(0.0), Scene::new());
    mount(&mut scene, list(page, position), 400.0, 400.0, now.scale);
    let mut story = Vec::new();
    for round in 0..rounds {
        for _ in 0..=random.below(3) {
            for _ in 0..random.below(3) {
                story.push(change(&mut now, &mut random, &mut next));
            }
            page.set(now.clone());
            match random.below(5) {
                0 => position.set(position.get_untracked() + random.pick(&[-150.0, 60.0, 500.0])),
                1 => fling(position, random.pick(&[-3_000.0, 900.0, 5_000.0])),
                _ => {}
            }
            flush(&mut scene, now.scale);
            testing::coast(0.02);
            animation::advance_by(random.pick(&[0.0, 0.05, 0.3]));
            testing::pass(Duration::from_millis(30));
            flush(&mut scene, now.scale);
        }
        come_to_rest(&mut scene, now.scale);
        now.at = position.get_untracked();
        pages.send(now.clone()).expect("the other thread is there");
        let anew = seen.recv().expect("it mounted the list");
        let last = &story[story.len().saturating_sub(6)..];
        let when = format!("seed {seed}, round {round}, after {last:?}");
        expect_rows_in_a_line(&now, &anew, &when);
        let at = see_all(&mut scene, position, &now);
        let is_there = (at - anew.at).abs() <= 1.0;
        assert!(is_there, "{when}: at {at} and {} anew, {now:?}", anew.at);
        let looks = shown(&scene);
        assert!(at != anew.at || looks == anew.looks, "{when}: {now:?}");
    }
}

#[test]
fn rows_that_change_at_random_stand_one_after_the_other() {
    let ((pages, to_mount), (mounted, seen)) = (channel(), channel());
    let other = std::thread::spawn(move || mount_all(&to_mount, &mounted));
    for seed in seeds(30) {
        compare(seed, 8, &pages, &seen);
    }
    drop(pages);
    other.join().expect("nothing failed there");
}

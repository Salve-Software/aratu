use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::Scene;

use crate::host::{baking, flush, testing};
use crate::{
    Element, Rgba, Signal, Spring, Transition, animation, column, list, measured_list, mount, row,
    signal, text,
};

const TALL: f32 = 50.0;

fn flush(scene: &mut Scene) {
    flush::flush(scene, 300.0, 400.0, 1.0);
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    flush(&mut scene);
    scene
}

fn pass(scene: &mut Scene, seconds: f32) {
    animation::advance(seconds);
    flush(scene);
}

fn model() -> Spring {
    Spring::new(3.0, 1.0)
}

type Items = Signal<Vec<u32>>;

fn color(id: u32) -> Rgba {
    let [low, high, ..] = id.to_le_bytes();
    Rgba::rgb(low, high, 77)
}

fn take_out(items: Items, at: usize) {
    items.update(|items| {
        items.remove(at);
    });
}

fn tile(items: Items, index: Signal<usize>) -> Element {
    let id = move || items.with(|items| items[index.get()]);
    row()
        .background(move || color(id()))
        .animate_layout(model())
        .transition(Transition::fade().spring(model()))
}

fn tiles(items: Items) -> Element {
    let rows = list(
        move || items.with(Vec::len),
        TALL,
        move |index| tile(items, index),
    );
    rows.keys(move |index| items.with(|items| items[index]))
}

fn drawn(scene: &Scene) -> Vec<(u32, f32, f32)> {
    let mut drawn = Vec::new();
    for id in scene.order() {
        let place = scene[*id].placement();
        let quads = &scene[*id].quads;
        for (rect, style) in quads.rects().iter().zip(quads.styles()) {
            let [low, high, mark, _] = style.fill.0;
            let y = rect.y + place.offset[1];
            let is_seen = y + rect.h > 0.0 && y < 400.0 && place.opacity > 0.0;
            if mark == 77 && rect.w > 0.0 && is_seen {
                let id = u32::from(low) | u32::from(high) << 8;
                drawn.push((id, y, place.opacity));
            }
        }
    }
    drawn.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    drawn
}

fn at(scene: &Scene, id: u32) -> Option<(f32, f32)> {
    let mut drawn = drawn(scene).into_iter();
    let (_, y, shows) = drawn.find(|(one, ..)| *one == id)?;
    Some((y, shows))
}

fn in_order(ids: impl IntoIterator<Item = u32>, from: f32) -> Vec<(u32, f32, f32)> {
    let places = (0..).map(|row| from + row as f32 * TALL);
    ids.into_iter()
        .zip(places)
        .map(|(id, y)| (id, y, 1.0))
        .collect()
}

#[test]
fn a_row_taken_out_fades_where_it_was_and_the_ones_below_close_the_gap() {
    let items = signal((1..=100).collect::<Vec<u32>>());
    let mut scene = open(tiles(items).fill());
    assert_eq!(drawn(&scene), in_order(1..=8, 0.0));
    assert!(
        !animation::needs_frames(),
        "what is there from the start is there"
    );

    take_out(items, 2);
    flush(&mut scene);
    assert_eq!(
        drawn(&scene),
        in_order(1..=8, 0.0),
        "as it was, to set off from"
    );
    pass(&mut scene, 0.1);
    let (y, shows) = at(&scene, 3).expect("on its way out");
    assert!(y == 100.0 && shows > 0.0 && shows < 1.0, "{y}, {shows}");
    let (four, eight) = (at(&scene, 4).expect("there"), at(&scene, 8).expect("there"));
    assert!(
        four.0 > 100.0 && four.0 < 150.0 && four.1 == 1.0,
        "{four:?}"
    );
    assert_eq!(eight.0 - four.0, 200.0, "all together");
    assert_eq!(at(&scene, 2), Some((50.0, 1.0)));

    pass(&mut scene, 5.0);
    flush(&mut scene);
    assert_eq!(drawn(&scene), in_order([1, 2, 4, 5, 6, 7, 8, 9], 0.0));
    assert!(!animation::needs_frames());
}

#[test]
fn rows_that_were_not_mounted_come_along_from_past_the_end() {
    let items = signal((1..=100).collect::<Vec<u32>>());
    let mut scene = open(tiles(items).fill());
    items.update(|items| drop(items.drain(1..6)));
    flush(&mut scene);
    assert_eq!(drawn(&scene), in_order(1..=8, 0.0));
    let mut last = 400.0;
    for _ in 0..8 {
        pass(&mut scene, 0.02);
        let (seven, _) = at(&scene, 7).expect("there");
        for id in 8..=13 {
            let ahead = (id - 7) as f32 * TALL;
            let there = at(&scene, id).map(|(y, shows)| (y - seven, shows));
            assert!(
                there.is_none_or(|there| there == (ahead, 1.0)),
                "{id}: {there:?}"
            );
        }
        assert!(seven < last);
        last = seven;
    }
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene), in_order([1, 7, 8, 9, 10, 11, 12, 13], 0.0));
}

#[test]
fn a_new_row_comes_where_the_others_make_room_for_it() {
    let items = signal((1..=100).collect::<Vec<u32>>());
    let mut scene = open(tiles(items).fill());
    items.update(|items| items.insert(2, 500));
    flush(&mut scene);
    assert_eq!(at(&scene, 500), None, "not yet");
    assert_eq!(at(&scene, 3), Some((100.0, 1.0)));
    pass(&mut scene, 0.1);
    let (y, shows) = at(&scene, 500).expect("on its way in");
    assert!(y == 100.0 && shows > 0.0 && shows < 1.0);
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene), in_order([1, 2, 500, 3, 4, 5, 6, 7], 0.0));

    items.update(|items| items.insert(0, 501));
    flush(&mut scene);
    assert_eq!(
        at(&scene, 1),
        Some((0.0, 1.0)),
        "at the very top they make room too"
    );
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene), in_order([501, 1, 2, 500, 3, 4, 5, 6], 0.0));
}

#[test]
fn rows_that_change_places_cross() {
    let items = signal((1..=100).collect::<Vec<u32>>());
    let mut scene = open(tiles(items).fill());
    items.update(|items| items.swap(1, 6));
    flush(&mut scene);
    assert_eq!(drawn(&scene), in_order(1..=8, 0.0));
    pass(&mut scene, 0.1);
    let [two, seven] = [2, 7].map(|id| at(&scene, id).expect("there").0);
    assert!(two > 50.0 && seven < 300.0);
    assert!((two + seven - 350.0).abs() < 1.1, "{two} and {seven}");
    assert_eq!(at(&scene, 4), Some((150.0, 1.0)));
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene), in_order([1, 7, 3, 4, 5, 6, 2, 8], 0.0));
}

#[test]
fn what_is_in_sight_stays_there_when_rows_come_or_go_above_it() {
    let items = signal((1..=1_000).collect::<Vec<u32>>());
    let position = signal(0.0);
    let mut scene = open(tiles(items).fill().position(position));
    position.set(2_020.0);
    flush(&mut scene);
    let seen = drawn(&scene);
    assert_eq!(seen[0], (41, -20.0, 1.0));

    items.update(|items| drop(items.splice(0..0, 5_000..5_100)));
    flush(&mut scene);
    assert_eq!((drawn(&scene), position.get()), (seen.clone(), 7_020.0));
    items.update(|items| drop(items.drain(50..105)));
    flush(&mut scene);
    assert_eq!((drawn(&scene), position.get()), (seen.clone(), 4_270.0));
    assert!(!animation::needs_frames(), "nothing moved");

    items.update(|items| items.retain(|id| *id != 43 && *id != 20));
    flush(&mut scene);
    assert_eq!((drawn(&scene), position.get()), (seen, 4_220.0));
    pass(&mut scene, 5.0);
    assert_eq!(at(&scene, 42), Some((30.0, 1.0)), "above what left");
    assert_eq!(at(&scene, 44), Some((80.0, 1.0)), "in its place");
}

#[test]
fn what_is_in_sight_stays_there_when_thousands_of_rows_come_above_it() {
    let items = signal((1..=1_000).collect::<Vec<u32>>());
    let position = signal(0.0);
    let mut scene = open(tiles(items).fill().position(position));
    position.set(2_020.0);
    flush(&mut scene);
    let seen = drawn(&scene);
    items.update(|items| drop(items.splice(0..0, 5_000..8_000)));
    flush(&mut scene);
    assert_eq!((drawn(&scene), position.get()), (seen, 152_020.0));
}

#[test]
fn a_list_with_other_items_is_not_searched_to_its_end() {
    let asked = Rc::new(Cell::new(0));
    let (items, count) = (signal(0), 100_000);
    let keys = {
        let asked = Rc::clone(&asked);
        move |index: usize| {
            asked.set(asked.get() + 1);
            items.get() + index
        }
    };
    let row = |_| row().background(Rgba::BLACK);
    let list = list(move || count, TALL, row).keys(keys).fill();
    let mut scene = open(list);
    asked.set(0);
    items.set(1_000_000);
    flush(&mut scene);
    assert!(asked.get() < 700, "{} keys", asked.get());
}

#[test]
fn a_row_that_is_leaving_stays_in_place_when_others_come_above_it() {
    let items = signal((1..=1_000).collect::<Vec<u32>>());
    let position = signal(0.0);
    let mut scene = open(tiles(items).fill().position(position));
    position.set(2_000.0);
    flush(&mut scene);
    items.update(|items| items.retain(|id| *id != 43));
    flush(&mut scene);
    pass(&mut scene, 0.1);
    let (leaving, below) = (at(&scene, 43), at(&scene, 44));
    let (y, shows) = leaving.expect("on its way out");
    assert!(y == 100.0 && shows > 0.0 && shows < 1.0, "{y}, {shows}");

    items.update(|items| drop(items.splice(0..0, 5_000..5_100)));
    flush(&mut scene);
    assert_eq!(position.get(), 7_000.0);
    assert_eq!((at(&scene, 43), at(&scene, 44)), (leaving, below));
    pass(&mut scene, 0.05);
    assert_eq!(at(&scene, 43).map(|(y, _)| y), Some(100.0));
}

#[test]
fn the_row_at_the_top_that_leaves_has_the_ones_below_come_up() {
    let items = signal((1..=100).collect::<Vec<u32>>());
    let position = signal(0.0);
    let mut scene = open(tiles(items).fill().position(position));
    position.set(510.0);
    flush(&mut scene);
    items.update(|items| items.retain(|id| *id != 11));
    flush(&mut scene);
    pass(&mut scene, 5.0);
    assert_eq!(position.get(), 510.0);
    assert_eq!(at(&scene, 12), Some((-10.0, 1.0)));

    items.update(|items| items.retain(|id| !(5..=14).contains(id)));
    flush(&mut scene);
    assert_eq!(at(&scene, 15), Some((140.0, 1.0)), "from where it was");
    pass(&mut scene, 5.0);
    assert_eq!(at(&scene, 15), Some((0.0, 1.0)), "all at the top left");
}

#[test]
fn a_list_at_its_end_comes_down_as_its_last_row_leaves() {
    let items = signal((1..=20).collect::<Vec<u32>>());
    let position = signal(0.0);
    let mut scene = open(tiles(items).fill().position(position));
    position.set(10_000.0);
    flush(&mut scene);
    let before = drawn(&scene);
    assert_eq!(before, in_order(13..=20, 0.0));
    take_out(items, 19);
    flush(&mut scene);
    assert_eq!((drawn(&scene), position.get()), (before, 550.0));
    pass(&mut scene, 0.05);
    let (nineteen, _) = at(&scene, 19).expect("there");
    assert!(nineteen > 300.0 && nineteen < 350.0, "{nineteen}");
    let (twelve, shows) = at(&scene, 12).expect("from above");
    assert!((nineteen - twelve - 350.0).abs() < 1.1 && shows == 1.0);
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene), in_order(12..=19, 0.0));
}

#[test]
fn a_row_keeps_what_is_its_own_wherever_it_goes() {
    let items = signal((1..=100).collect::<Vec<u32>>());
    let built = Rc::new(Cell::new(0));
    let builds = Rc::clone(&built);
    let taps = signal(Vec::new());
    let rows = list(
        move || items.with(Vec::len),
        TALL,
        move |index| {
            builds.set(builds.get() + 1);
            let own = signal(0);
            tile(items, index).on_tap(move || {
                own.update(|own| *own += 1);
                let id = items.with(|items| items[index.get()]);
                taps.update(|taps| taps.push((id, own.get())));
            })
        },
    );
    let keyed = rows.keys(move |index| items.with(|items| items[index]));
    let mut scene = open(keyed.fill());
    let tap = |scene: &mut Scene, y: f32| testing::press(scene, 10.0, y);
    let first = built.get();
    tap(&mut scene, 260.0);
    items.update(|items| drop(items.drain(1..4)));
    flush(&mut scene);
    pass(&mut scene, 5.0);
    tap(&mut scene, 110.0);
    items.update(|items| items.rotate_left(1));
    flush(&mut scene);
    pass(&mut scene, 5.0);
    tap(&mut scene, 60.0);
    assert_eq!(taps.get(), [(6, 1), (6, 2), (6, 3)]);
    let more = built.get() - first;
    assert!(more <= 4, "{more} more rows built, for the ones that left");
}

#[test]
fn a_row_with_no_way_out_is_gone_at_once() {
    let items = signal((1..=10).collect::<Vec<u32>>());
    let rows = list(
        move || items.with(Vec::len),
        TALL,
        move |index| row().background(move || color(items.with(|items| items[index.get()]))),
    );
    let keyed = rows.keys(move |index| items.with(|items| items[index]));
    let mut scene = open(keyed.fill());
    take_out(items, 2);
    flush(&mut scene);
    assert_eq!(drawn(&scene), in_order([1, 2, 4, 5, 6, 7, 8, 9], 0.0));
    assert!(!animation::needs_frames());
    items.set(vec![7]);
    flush(&mut scene);
    assert_eq!(drawn(&scene), in_order([7], 0.0));
}

#[test]
fn rows_of_a_list_that_was_empty_come() {
    let items = signal(Vec::new());
    let mut scene = open(tiles(items).fill());
    items.set(vec![1, 2, 3]);
    flush(&mut scene);
    assert_eq!(drawn(&scene), []);
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene), in_order(1..=3, 0.0));
}

#[test]
fn a_change_asks_for_the_keys_near_what_shows_and_no_others() {
    let items = signal((1..=60_000).collect::<Vec<u32>>());
    let asked = Rc::new(Cell::new(0));
    let asks = Rc::clone(&asked);
    let rows = list(
        move || items.with(Vec::len),
        TALL,
        move |index| tile(items, index),
    );
    let keyed = rows.keys(move |index| {
        asks.set(asks.get() + 1);
        items.with(|items| items[index])
    });
    let position = signal(1_000_000.0);
    let mut scene = open(keyed.fill().position(position));
    let mut asks_of = |change: &mut dyn FnMut(&mut Vec<u32>)| {
        asked.set(0);
        items.update(change);
        flush(&mut scene);
        asked.get()
    };
    assert!(asks_of(&mut |_| {}) <= 12, "the rows mounted");
    assert!(asks_of(&mut |items| items.retain(|id| *id != 4)) <= 40);
    assert!(asks_of(&mut |items| items.retain(|id| *id != 20_003)) <= 1_100);
}

#[test]
fn rows_under_a_padding_that_shows_stay_as_one_comes_above_and_close_the_gap_of_the_first() {
    let items = signal((1..=100).collect::<Vec<u32>>());
    let position = signal(10.0);
    let list = tiles(items).fill().padding(60.0);
    let mut scene = open(list.position(position));
    assert_eq!(at(&scene, 1), Some((50.0, 1.0)));
    items.update(|items| items.insert(0, 300));
    flush(&mut scene);
    assert_eq!(at(&scene, 1), Some((50.0, 1.0)));
    pass(&mut scene, 5.0);
    assert_eq!((at(&scene, 1), position.get()), (Some((50.0, 1.0)), 60.0));

    position.set(10.0);
    flush(&mut scene);
    take_out(items, 0);
    flush(&mut scene);
    pass(&mut scene, 5.0);
    assert_eq!((at(&scene, 1), position.get()), (Some((50.0, 1.0)), 10.0));
}

#[test]
fn measured_rows_take_their_heights_along() {
    let items = signal((1..=200).collect::<Vec<u32>>());
    let position = signal(0.0);
    let rows = measured_list(
        move || items.with(Vec::len),
        30.0,
        move |index| {
            let id = move || items.with(|items| items[index.get()]);
            tile(items, index).child(column().height(move || 20.0 + (id() % 5) as f32 * 10.0))
        },
    );
    let keyed = rows.keys(move |index| items.with(|items| items[index]));
    let mut scene = open(keyed.fill().position(position));
    for scrolled in [300.0, 900.0, 1_500.0, 700.0] {
        position.set(scrolled);
        flush(&mut scene);
    }
    let seen = drawn(&scene);
    items.update(|items| drop(items.splice(0..0, 300..304)));
    flush(&mut scene);
    assert_eq!(drawn(&scene), seen, "in place, whatever came above");
    items.update(|items| drop(items.drain(0..4)));
    flush(&mut scene);
    assert_eq!(drawn(&scene), seen);
    assert_eq!(position.get(), 700.0, "their heights were known");

    let gone = seen[3].0;
    items.update(|items| items.retain(|id| *id != gone));
    flush(&mut scene);
    assert_eq!(drawn(&scene), seen, "as it was, to set off from");
    pass(&mut scene, 5.0);
    assert_eq!(at(&scene, seen[4].0), Some((seen[3].1, 1.0)));
}

#[test]
fn the_ways_of_the_rows_are_told_to_the_scene_at_once() {
    let items = signal((1..=100).collect::<Vec<u32>>());
    let mut scene = open(tiles(items).fill());
    take_out(items, 2);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let ways = scene
        .layers()
        .iter()
        .filter(|layer| layer.track().is_some());
    assert!(ways.count() >= 6);
    assert!(!animation::needs_frames(), "no frame is needed");
    baking::unbake();
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene)[2], (4, 100.0, 1.0));
}

#[test]
fn a_list_with_no_keys_is_as_it_was() {
    let items = signal((1..=100).collect::<Vec<u32>>());
    let rows = list(
        move || items.with(Vec::len),
        TALL,
        move |index| tile(items, index).child(text("a")),
    );
    let mut scene = open(rows.fill());
    take_out(items, 2);
    flush(&mut scene);
    assert!(!animation::needs_frames());
    assert_eq!(drawn(&scene), in_order([1, 2, 4, 5, 6, 7, 8, 9], 0.0));
}

use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::Scene;
use aratu_shell::Insets;

use crate::host::{environment, flush, scrolling, testing};
use crate::{
    Element, Rgba, Signal, Spring, Transition, animation, column, list, measured_list, mount, row,
    safe_area, scroll, signal, variable_list,
};

const TALL: f32 = 50.0;
const WIDTH: f32 = 300.0;

fn show(scene: &mut Scene, height: f32) {
    flush::flush(scene, WIDTH, height, 1.0);
}

fn open(root: Element, height: f32) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, WIDTH, height, 1.0);
    show(&mut scene, height);
    scene
}

type Items = Signal<Vec<u32>>;

fn numbers(count: u32) -> Items {
    signal((1..=count).collect())
}

fn color(id: u32) -> Rgba {
    let [low, high, ..] = id.to_le_bytes();
    Rgba::rgb(low, high, 77)
}

fn tile(items: Items, index: Signal<usize>) -> Element {
    let id = move || items.with(|items| items.get(index.get()).copied().unwrap_or(0));
    row().background(move || color(id()))
}

fn tiles(items: Items) -> Element {
    let count = move || items.with(Vec::len);
    list(count, TALL, move |index| tile(items, index))
        .keys(move |index| items.with(|items| items[index]))
        .stick_to_end()
        .fill()
}

fn moving_tiles(items: Items) -> Element {
    let model = Spring::new(3.0, 1.0);
    let count = move || items.with(Vec::len);
    let moving = move |index| {
        tile(items, index)
            .animate_layout(model)
            .transition(Transition::fade().spring(model))
    };
    list(count, TALL, moving)
        .keys(move |index| items.with(|items| items[index]))
        .stick_to_end()
        .fill()
}

fn drawn(scene: &Scene, height: f32) -> Vec<(u32, f32)> {
    let mut drawn = Vec::new();
    for id in scene.order() {
        let place = scene[*id].placement();
        let quads = &scene[*id].quads;
        for (rect, style) in quads.rects().iter().zip(quads.styles()) {
            let [low, high, mark, _] = style.fill.0;
            let y = rect.y + place.offset[1];
            let is_seen = y + rect.h > 0.0 && y < height && place.opacity > 0.0;
            if mark == 77 && rect.w > 0.0 && is_seen {
                drawn.push((u32::from(low) | u32::from(high) << 8, y));
            }
        }
    }
    drawn.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    drawn
}

fn in_order(ids: impl IntoIterator<Item = u32>, from: f32) -> Vec<(u32, f32)> {
    let places = (0..).map(|row| from + row as f32 * TALL);
    ids.into_iter().zip(places).collect()
}

#[test]
fn every_kind_of_list_shows_its_end_first() {
    let items = numbers(1_000);
    let heights: Vec<f32> = (0..1_000)
        .map(|row| 30.0 + (row % 3) as f32 * 10.0)
        .collect();
    let tall = heights.clone();
    let kinds = [
        list(1_000, TALL, move |index| tile(items, index)),
        variable_list(heights, move |index| tile(items, index)),
        measured_list(1_000, 35.0, move |index| {
            let height = tall[index.get()];
            tile(items, index).height(height)
        }),
        scroll().each(
            move || items.get(),
            |id| *id,
            |id| row().height(TALL).shrink(0.0).background(color(id)),
        ),
    ];
    for list in kinds {
        let scene = open(list.stick_to_end().fill(), 400.0);
        let drawn = drawn(&scene, 400.0);
        let (last, y) = *drawn.last().expect("rows");
        let hit = scene
            .hit_test(10.0, 399.0)
            .expect("a row at the very bottom");
        let height = scene[hit.layer].quads.rect(hit.quad).expect("its box").h;
        assert_eq!((last, y + height), (1_000, 400.0));
        assert!(drawn[0].1 <= 0.0, "the view is full: {drawn:?}");
    }
}

#[test]
fn rows_that_come_at_the_end_are_followed_until_it_is_scrolled_away() {
    let items = numbers(100);
    let position = signal(0.0);
    let mut scene = open(tiles(items).position(position), 400.0);
    assert_eq!(position.get(), 4_600.0);
    items.update(|items| items.extend([101, 102]));
    show(&mut scene, 400.0);
    assert_eq!(drawn(&scene, 400.0), in_order(95..=102, 0.0));

    scrolling::scroll_at(&scene, 10.0, 10.0, 0.0, -120.0);
    show(&mut scene, 400.0);
    let away = drawn(&scene, 400.0);
    items.update(|items| items.push(103));
    show(&mut scene, 400.0);
    assert_eq!(drawn(&scene, 400.0), away, "what is read stays");

    scrolling::scroll_at(&scene, 10.0, 10.0, 0.0, 5_000.0);
    items.update(|items| items.push(104));
    show(&mut scene, 400.0);
    assert_eq!(drawn(&scene, 400.0), in_order(97..=104, 0.0), "back at it");

    position.set(0.0);
    show(&mut scene, 400.0);
    items.update(|items| items.push(105));
    show(&mut scene, 400.0);
    assert_eq!(drawn(&scene, 400.0), in_order(1..=8, 0.0));
    position.set(f64::INFINITY);
    show(&mut scene, 400.0);
    assert_eq!(drawn(&scene, 400.0), in_order(98..=105, 0.0));
}

#[test]
fn a_view_that_changes_height_keeps_what_is_at_its_bottom() {
    let position = signal(0.0);
    let mut scene = open(tiles(numbers(100)).position(position), 400.0);
    show(&mut scene, 130.0);
    assert_eq!(drawn(&scene, 130.0), in_order(98..=100, -20.0));
    show(&mut scene, 400.0);
    assert_eq!(drawn(&scene, 400.0), in_order(93..=100, 0.0));

    position.set(1_000.0);
    show(&mut scene, 400.0);
    assert_eq!(drawn(&scene, 400.0), in_order(21..=28, 0.0));
    show(&mut scene, 130.0);
    assert_eq!(drawn(&scene, 130.0), in_order(26..=28, -20.0));
    show(&mut scene, 400.0);
    assert_eq!(drawn(&scene, 400.0), in_order(21..=28, 0.0));

    position.set(30.0);
    show(&mut scene, 400.0);
    show(&mut scene, 1_000.0);
    assert_eq!(position.get(), 0.0, "there is nothing above the first row");
}

#[test]
fn padding_at_the_end_is_not_a_part_of_the_view() {
    let covered = signal(0.0);
    let position = signal(0.0);
    let padding = move || Insets::bottom(covered.get());
    let root = tiles(numbers(100))
        .position(position)
        .padding_edges(padding);
    let mut scene = open(root, 400.0);
    position.set(1_000.0);
    show(&mut scene, 400.0);
    covered.set(250.0);
    show(&mut scene, 400.0);
    assert_eq!(position.get(), 1_250.0);
    position.set(f64::INFINITY);
    show(&mut scene, 400.0);
    covered.set(0.0);
    show(&mut scene, 400.0);
    assert_eq!(drawn(&scene, 400.0), in_order(93..=100, 0.0));
}

#[test]
fn a_few_rows_are_at_the_bottom() {
    let items = numbers(2);
    let mut scene = open(tiles(items), 220.0);
    assert_eq!(drawn(&scene, 220.0), in_order(1..=2, 120.0));
    items.update(|items| items.push(3));
    show(&mut scene, 220.0);
    assert_eq!(drawn(&scene, 220.0), in_order(1..=3, 70.0));
    items.update(|items| items.extend([4, 5]));
    show(&mut scene, 220.0);
    assert_eq!(drawn(&scene, 220.0), in_order(1..=5, -30.0));
    items.update(|items| items.truncate(1));
    show(&mut scene, 220.0);
    assert_eq!(drawn(&scene, 220.0), in_order([1], 170.0));
    items.update(Vec::clear);
    show(&mut scene, 220.0);
    items.update(|items| items.extend(1..=9));
    show(&mut scene, 220.0);
    assert_eq!(drawn(&scene, 220.0), in_order(5..=9, -30.0));
}

#[test]
fn rows_that_come_above_do_not_move_what_is_in_sight_even_at_the_very_top() {
    let items = signal((100..200).collect::<Vec<u32>>());
    let position = signal(0.0);
    let mut scene = open(tiles(items).position(position), 400.0);
    for from in [0.0, 730.0] {
        position.set(from);
        show(&mut scene, 400.0);
        let before = drawn(&scene, 400.0);
        items.update(|items| drop(items.splice(0..0, 500..530)));
        show(&mut scene, 400.0);
        assert_eq!(drawn(&scene, 400.0), before);
        assert_eq!(position.get(), from + 1_500.0);
        items.update(|items| drop(items.drain(..30)));
        show(&mut scene, 400.0);
        assert_eq!(drawn(&scene, 400.0), before);
    }
}

#[test]
fn a_new_row_pushes_the_others_up_with_their_spring() {
    for (count, goes_there) in [(3, false), (3, true), (100, false), (100, true)] {
        let items = numbers(count);
        let position = signal(0.0);
        let mut scene = open(moving_tiles(items).position(position), 400.0);
        let before = drawn(&scene, 400.0);
        items.update(|items| items.push(500));
        if goes_there {
            position.set(f64::INFINITY);
        }
        show(&mut scene, 400.0);
        assert_eq!(drawn(&scene, 400.0), before, "as it was, to set off from");
        animation::advance(0.1);
        show(&mut scene, 400.0);
        let now = drawn(&scene, 400.0);
        let last = now.iter().find(|(id, _)| *id == count).expect("there").1;
        assert!(last > 300.0 && last < 350.0, "{last}");
        animation::advance(5.0);
        show(&mut scene, 400.0);
        let after = drawn(&scene, 400.0);
        assert_eq!(after.last(), Some(&(500, 350.0)));
        assert_eq!(after[after.len() - 2], (count, 300.0));
    }
}

#[test]
fn a_row_that_leaves_fades_where_it_was_whatever_the_others_do() {
    for (count, gone) in [(4, 3), (100, 99), (100, 100)] {
        let items = numbers(count);
        let mut scene = open(moving_tiles(items), 400.0);
        let place = |scene: &Scene, wanted: u32| {
            let mut drawn = drawn(scene, 400.0).into_iter();
            drawn.find(|(id, _)| *id == wanted).map(|(_, y)| y)
        };
        let was = place(&scene, gone).expect("in sight");
        items.update(|items| items.retain(|id| *id != gone));
        show(&mut scene, 400.0);
        assert_eq!(place(&scene, gone), Some(was));
        animation::advance(0.05);
        show(&mut scene, 400.0);
        if gone < count {
            assert_eq!(place(&scene, gone), Some(was), "{gone} of {count}");
        }
        items.update(|items| items.extend([700, 701, 702]));
        show(&mut scene, 400.0);
        if gone < count {
            assert_eq!(place(&scene, gone), Some(was), "while others come");
        }
        animation::advance(5.0);
        show(&mut scene, 400.0);
        show(&mut scene, 400.0);
        assert_eq!(place(&scene, gone), None);
        assert_eq!(place(&scene, 702), Some(350.0));
    }
}

#[test]
fn rows_of_unknown_heights_end_at_the_bottom_from_the_first_frame() {
    for (estimate, real) in [(20.0, 90.0), (200.0, 24.0)] {
        let builds = Rc::new(Cell::new(0));
        let built = Rc::clone(&builds);
        let items = numbers(5_000);
        let rows = measured_list(
            move || items.with(Vec::len),
            estimate,
            move |index| {
                built.set(built.get() + 1);
                tile(items, index).height(real)
            },
        );
        let mut scene = open(rows.stick_to_end().fill(), 400.0);
        let last = *drawn(&scene, 400.0).last().expect("rows");
        assert_eq!(last, (5_000, 400.0 - real));
        assert!(builds.get() < 45, "{} rows built", builds.get());

        items.update(|items| items.push(5_001));
        show(&mut scene, 400.0);
        let last = *drawn(&scene, 400.0).last().expect("rows");
        assert_eq!(last, (5_001, 400.0 - real));
    }
}

#[test]
fn content_follows_the_finger_while_the_view_changes_under_it() {
    let position = signal(0.0);
    let mut scene = open(tiles(numbers(100)).position(position), 200.0);
    testing::pointer_down(&mut scene, 10.0, 20.0, true, 0.0);
    testing::pointer_move(10.0, 40.0, 0.01);
    let start = position.get();
    testing::pointer_move(10.0, 140.0, 0.02);
    show(&mut scene, 200.0);
    assert_eq!(position.get(), start - 100.0);
    testing::pointer_move(10.0, 200.0, 0.03);
    show(&mut scene, 260.0);
    assert_eq!(position.get(), start - 160.0, "the finger only");
    testing::pointer_up(&scene, 10.0, 200.0, 5.0);
    show(&mut scene, 260.0);
    show(&mut scene, 300.0);
    assert_eq!(position.get(), start - 200.0, "with the bottom again");
}

#[test]
fn an_app_that_gives_a_position_starts_there() {
    let position = signal(500.0);
    let scene = open(tiles(numbers(100)).position(position), 400.0);
    assert_eq!(drawn(&scene, 400.0), in_order(11..=18, 0.0));
}

#[test]
fn rows_that_the_keyboard_pushes_out_stay_mounted_while_it_comes() {
    let items = numbers(100);
    let root = column()
        .fill()
        .padding_edges(|| Insets::bottom(safe_area().bottom))
        .child(tiles(items));
    let mut scene = open(root, 600.0);
    let first = drawn(&scene, 600.0)[0].0;
    environment::set_safe_area(Insets::bottom(400.0));
    show(&mut scene, 600.0);
    let places = drawn(&scene, 600.0);
    assert_eq!(places.last(), Some(&(100, 150.0)));
    let mounted = testing::mounted_rows();
    assert!(mounted.contains(&(first as usize - 1)), "{mounted:?}");
    environment::set_safe_area(Insets::default());
}

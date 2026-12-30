use std::time::Duration;

use aratu_scene::{QuadKind, QuadStyle, Radii, Rect, Rgba, Scene};
use aratu_shell::{Appearance, Pointer};

use super::in_window;
use crate::host::{flush, gestures};
use crate::{
    Element, Headless, Signal, column, list, list_of, mount, row, signal, sleep, spawn, text,
    variable_list,
};

const ROW: f32 = 40.0;
const PAPER: Rgba = Rgba::rgb(250, 250, 240);
const NIGHT: Rgba = Rgba::rgb(20, 24, 23);

type Moves = Signal<Vec<(usize, usize)>>;

fn put(items: Signal<Vec<u32>>, moves: Moves) -> impl Fn(usize, usize) {
    move |from, to| {
        moves.update(|moves| moves.push((from, to)));
        items.update(|items| {
            let item = items.remove(from);
            items.insert(to, item);
        });
    }
}

fn mark(id: u32) -> Rgba {
    Rgba::rgb(200, id as u8, 0)
}

struct Shelf {
    app: Headless,
    items: Signal<Vec<u32>>,
    moves: Moves,
    position: Signal<f64>,
}

impl Shelf {
    fn new(count: u32, heights: Option<fn(u32) -> f32>) -> Self {
        let (items, moves) = (signal((0..count).collect::<Vec<_>>()), signal(Vec::new()));
        let position = signal(0.0);
        let app = Headless::new(300.0, 400.0, 3.0, move || {
            let item = move |index: usize| items.with(|items| items.get(index).copied());
            let build = move |index: Signal<usize>| {
                let id = move || item(index.get()).unwrap_or(0);
                let mark = row().size(10.0, 10.0).background(move || mark(id()));
                row()
                    .child(mark)
                    .child(text(move || format!("Item {}", id())))
            };
            let rows = match heights {
                None => list(move || items.with(Vec::len), ROW, build),
                Some(height) => {
                    let heights =
                        move || items.with(|items| items.iter().map(|id| height(*id)).collect());
                    variable_list(heights, build)
                }
            };
            let rows = rows.keys(item).reorderable(put(items, moves));
            column()
                .fill()
                .background(PAPER)
                .child(row().height(50.0).shrink(0.0))
                .child(rows.position(position).height(300.0))
        });
        Self {
            app,
            items,
            moves,
            position,
        }
    }

    fn places_of(&self, id: u32) -> Vec<Rect> {
        let scene = self.app.scene();
        let mut places = Vec::new();
        for layer in scene.order().iter().map(|layer| &scene[*layer]) {
            let quads = layer.quads.rects().iter().zip(layer.quads.styles());
            let own = quads.filter(|(rect, style)| rect.w > 0.0 && style.fill == mark(id));
            let seen = own.filter(|_| layer.opacity() > 0.0);
            places.extend(seen.map(|(rect, _)| in_window(layer, *rect)));
        }
        places
    }

    fn top_of(&self, id: u32) -> f32 {
        let places = self.places_of(id);
        assert_eq!(places.len(), 1, "item {id} is seen once: {places:?}");
        places[0].y
    }
}

fn middle_of(index: usize) -> [f32; 2] {
    [150.0, 50.0 + ROW * (index as f32 + 0.5)]
}

#[test]
fn a_row_that_is_held_goes_where_the_finger_takes_it() {
    let mut shelf = Shelf::new(7, None);
    shelf.app.drag_held(middle_of(1), middle_of(4), 0.4);
    assert_eq!(shelf.items.get(), [0, 2, 3, 4, 1, 5, 6]);
    assert_eq!(shelf.moves.get(), [(1, 2), (2, 3), (3, 4)]);
    shelf.app.settle();
    for (at, id) in shelf.items.get().into_iter().enumerate() {
        assert_eq!(shelf.top_of(id), 50.0 + ROW * at as f32);
    }

    shelf.app.drag_held(middle_of(6), middle_of(0), 0.4);
    assert_eq!(shelf.items.get(), [6, 0, 2, 3, 4, 1, 5]);
}

#[test]
fn it_stays_under_the_finger_and_the_others_make_room() {
    let mut shelf = Shelf::new(7, None);
    shelf.app.press(middle_of(1));
    shelf.app.advance(0.6);
    let [x, y] = middle_of(1);
    for by in [10.0, 23.0] {
        shelf.app.move_finger([x, y + by], 0.02);
        assert_eq!(shelf.top_of(1), 50.0 + ROW + by);
        assert_eq!(shelf.top_of(2), 50.0 + 2.0 * ROW, "not passed yet");
    }
    shelf.app.move_finger([x, y + 30.0], 0.02);
    assert_eq!(shelf.items.get()[..3], [0, 2, 1]);
    assert_eq!(shelf.top_of(1), 50.0 + ROW + 30.0);
    let on_its_way = shelf.top_of(2);
    assert!(on_its_way > 50.0 + ROW && on_its_way <= 50.0 + 2.0 * ROW);
    shelf.app.move_finger([x, y + 18.0], 0.02);
    assert_eq!(shelf.items.get()[..3], [0, 2, 1], "a finger that trembles");
    shelf.app.advance(2.0);
    assert_eq!(shelf.top_of(2), 50.0 + ROW);

    shelf.app.lift();
    let before = shelf.top_of(1);
    assert_eq!(before, 50.0 + ROW + 18.0, "it sets off from the finger");
    shelf.app.settle();
    assert_eq!(shelf.top_of(1), 50.0 + 2.0 * ROW);
}

#[test]
fn rows_of_other_heights_are_passed_by_their_own() {
    let mut shelf = Shelf::new(6, Some(|id| if id == 2 { 100.0 } else { 30.0 }));
    shelf
        .app
        .drag_held([150.0, 95.0], [150.0, 95.0 + 58.0], 0.2);
    assert_eq!(shelf.items.get(), [0, 1, 2, 3, 4, 5], "most of it is ahead");
    shelf.app.settle();
    shelf
        .app
        .drag_held([150.0, 95.0], [150.0, 95.0 + 75.0], 0.2);
    assert_eq!(shelf.items.get(), [0, 2, 1, 3, 4, 5]);
    shelf.app.settle();
    assert_eq!(shelf.top_of(1), 50.0 + 130.0);
}

#[test]
fn near_an_edge_the_list_scrolls_and_the_row_goes_on() {
    let mut shelf = Shelf::new(100, None);
    shelf.app.press(middle_of(2));
    shelf.app.advance(0.6);
    shelf.app.move_finger([150.0, 345.0], 0.2);
    shelf.app.advance(2.0);
    let scrolled = shelf.position.get();
    assert!(scrolled > 600.0, "{scrolled}");
    let index = shelf.items.get().iter().position(|id| *id == 2);
    let index = index.expect("it is in the list");
    let top = index as f64 * f64::from(ROW) - scrolled + 50.0;
    assert!((top - 325.0).abs() < 41.0, "row {index} is at {top}");
    assert_eq!(shelf.top_of(2), 325.0, "it stays under the finger");

    shelf.app.move_finger([150.0, 200.0], 0.1);
    let rested = shelf.position.get();
    shelf.app.advance(1.0);
    assert_eq!(shelf.position.get(), rested, "away from the edge it rests");
    shelf.app.lift();
    shelf.app.settle();
    let index = shelf.items.get().iter().position(|id| *id == 2);
    let top = index.expect("it is there") as f64 * f64::from(ROW) - rested + 50.0;
    assert!((f64::from(shelf.top_of(2)) - top).abs() <= 0.5, "at {top}");
}

#[test]
fn a_row_in_the_hand_stays_the_same_as_the_app_scrolls_its_list_away() {
    let mut shelf = Shelf::new(100, None);
    let [x, y] = middle_of(1);
    shelf.app.press([x, y]);
    shelf.app.advance(0.6);
    shelf.app.move_finger([x, y + 10.0], 0.05);
    for to in [900.0, 2_000.0, 1_000.0] {
        shelf.position.set(to);
        shelf.app.advance(0.1);
        assert_eq!(shelf.top_of(1), 50.0 + ROW + 10.0);
    }
    shelf.app.move_finger([x, y + 12.0], 0.05);
    let place = |shelf: &Shelf| {
        let index = shelf.items.get().iter().position(|id| *id == 1);
        let top = index.expect("it is in the list") as f64 * f64::from(ROW);
        (top - shelf.position.get()) as f32 + 50.0
    };
    assert!(
        (place(&shelf) - shelf.top_of(1)).abs() < 25.0,
        "among those in sight"
    );
    shelf.app.lift();
    shelf.app.settle();
    assert_eq!(shelf.top_of(1), place(&shelf));
}

#[test]
fn a_list_does_not_scroll_away_from_an_item_that_stays() {
    let position = signal(0.0);
    let mut app = Headless::new(300.0, 400.0, 3.0, move || {
        let build = |index: Signal<usize>| text(move || format!("Item {}", index.get()));
        let rows = list(100, ROW, build).keys(|index| index);
        rows.reorderable(|_, _| {}).position(position).fill()
    });
    app.press([150.0, 100.0]);
    app.advance(0.6);
    app.move_finger([150.0, 395.0], 0.2);
    app.advance(5.0);
    let scrolled = position.get();
    assert!((100.0..200.0).contains(&scrolled), "{scrolled}");
}

#[test]
fn a_row_that_lifts_shows_what_was_behind_it() {
    let mut shelf = Shelf::new(5, None);
    shelf.app.press(middle_of(1));
    shelf.app.advance(0.8);
    let scene = shelf.app.scene();
    let layers = scene.order().iter().map(|layer| &scene[*layer].quads);
    let quads = layers.flat_map(|quads| quads.rects().iter().zip(quads.styles()));
    let mut sheets = quads.filter(|(rect, _)| rect.w >= 300.0 && rect.h == ROW);
    assert!(sheets.any(|(_, style)| style.fill == PAPER));
}

#[test]
fn a_card_that_lifts_has_a_shadow_of_its_own_shape() {
    let card = |_| {
        let card = row().grow(1.0).radius(12.0).background(Rgba::WHITE);
        let icon = row().size(24.0, 24.0).background(mark(1));
        column().padding(8.0).child(card.child(icon))
    };
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let rows = list(3, 80.0, card).keys(|index| index);
        let page = column().fill().background(PAPER);
        page.child(rows.reorderable(|_, _| {}).height(240.0))
    });
    app.press([150.0, 120.0]);
    app.advance(0.8);
    let scene = app.scene();
    let layers = scene.order().iter().map(|layer| &scene[*layer].quads);
    let boxes = layers.flat_map(|quads| quads.rects().iter().zip(quads.styles()));
    let boxes: Vec<_> = boxes.collect();
    let is_shadow = |style: &QuadStyle| matches!(style.kind(), QuadKind::Shadow { .. });
    let shadow = boxes.iter().find(|(_, style)| is_shadow(style));
    let (_, shadow) = shadow.expect("a shadow");
    assert_eq!(shadow.radii(), Radii::all(12.0));
    let is_sheet = |(rect, style): &(&Rect, &QuadStyle)| rect.w >= 300.0 && style.fill == PAPER;
    let sheets = boxes.into_iter().filter(is_sheet);
    assert_eq!(sheets.count(), 1, "the page, and nothing around the card");
}

#[test]
fn a_row_that_lifts_in_the_dark_is_lighter_than_the_others() {
    let mut app = Headless::new(300.0, 240.0, 1.0, move || {
        let row = |_| row().background(NIGHT);
        let rows = list(3, 80.0, row).keys(|index| index);
        rows.reorderable(|_, _| {})
    });
    let shade = |app: &mut Headless| app.picture().pixels()[(120 * 300 + 150) * 4];
    for (appearance, is_lighter) in [(Appearance::Light, false), (Appearance::Dark, true)] {
        app.set_appearance(appearance);
        app.press([150.0, 120.0]);
        app.advance(1.5);
        assert_eq!(shade(&mut app) > NIGHT.0[0] + 10, is_lighter);
        app.lift();
        app.settle();
    }
}

#[test]
fn a_task_that_a_move_starts_goes_on_after_the_next_one() {
    let told = signal(0);
    let mut app = Headless::new(300.0, 240.0, 1.0, move || {
        let items = signal(vec![0, 1, 2, 3, 4]);
        let tell = move |from, to| {
            items.update(|items| {
                let item = items.remove(from);
                items.insert(to, item);
            });
            spawn(async move {
                sleep(Duration::from_millis(10)).await;
                told.set(told.get() + 1);
            });
        };
        let keys = move |index: usize| items.with(|items| items[index]);
        let rows = list(5, 40.0, |_| row()).keys(keys);
        rows.reorderable(tell)
    });
    app.drag_held([150.0, 20.0], [150.0, 60.0], 0.4);
    app.advance(1.0);
    assert_eq!(told.get(), 1);
}

#[test]
fn a_finger_that_comes_back_to_where_it_began_keeps_the_row() {
    let mut shelf = Shelf::new(7, None);
    let [x, y] = middle_of(1);
    shelf.app.press([x, y]);
    shelf.app.advance(0.6);
    shelf.app.move_finger([x, y + 30.0], 0.05);
    assert_eq!(shelf.items.get()[..3], [0, 2, 1]);
    shelf.app.move_finger([x, y], 0.05);
    assert_eq!(shelf.top_of(1), 50.0 + ROW);
}

#[test]
fn a_row_lands_without_a_jump() {
    let mut shelf = Shelf::new(7, None);
    let [x, y] = middle_of(1);
    shelf.app.press([x, y]);
    shelf.app.advance(0.6);
    shelf.app.move_finger([x, y + ROW], 0.01);
    shelf.app.advance(0.12);
    shelf.app.lift();
    for _ in 0..60 {
        shelf.app.advance(1.0 / 120.0);
        assert_eq!(shelf.top_of(1), 50.0 + 2.0 * ROW);
    }
}

#[test]
fn a_row_with_margins_is_lifted_and_lands_without_a_jump() {
    let at_the_right = 300.0 - 10.0 - 6.0;
    expect_no_jump_with_margins(false, column, 6.0);
    expect_no_jump_with_margins(true, column, at_the_right);
    expect_no_jump_with_margins(false, || column().right_to_left(), at_the_right);
}

fn expect_no_jump_with_margins(is_app_mirrored: bool, around: fn() -> Element, left: f32) {
    let items = signal((0..6).collect::<Vec<u32>>());
    let mut app = Headless::new(300.0, 400.0, 3.0, move || {
        let row = |id: Signal<u32>| {
            let mark = row().size(10.0, 10.0).background(move || mark(id.get()));
            row().height(48.0).margin(6.0).background(NIGHT).child(mark)
        };
        let rows = list_of(items, |id| *id, row);
        let rows = rows.reorderable(move |from, to| items.move_item(from, to));
        around().fill().child(rows.fill())
    });
    let place = |app: &Headless| {
        let scene = app.scene();
        let layers = scene.order().iter().map(|layer| &scene[*layer]);
        let mut places = layers.flat_map(|layer| {
            let quads = layer.quads.rects().iter().zip(layer.quads.styles());
            let own = quads.filter(|(rect, style)| rect.w > 0.0 && style.fill == mark(1));
            let seen = own.filter(|_| layer.opacity() > 0.0);
            seen.map(|(rect, _)| in_window(layer, *rect))
        });
        let place = places.next().expect("a mark");
        assert!(places.next().is_none(), "it is seen once");
        [place.x, place.y]
    };
    Headless::set_right_to_left(is_app_mirrored);
    app.settle();
    assert_eq!(place(&app), [left, 66.0]);
    app.press([150.0, 90.0]);
    app.advance(0.8);
    assert_eq!(place(&app), [left, 66.0], "it stays there as it lifts");
    app.move_finger([150.0, 200.0], 0.2);
    app.lift();
    let mut before = place(&app);
    for _ in 0..120 {
        app.advance(1.0 / 120.0);
        let now = place(&app);
        let is_near = (0..2).all(|side| (now[side] - before[side]).abs() < 4.0);
        assert!(is_near, "from {before:?} to {now:?}");
        before = now;
    }
    assert_eq!(before, [left, 186.0]);
}

#[test]
fn its_shadow_fades_when_it_is_let_go_where_it_lands() {
    let mut shelf = Shelf::new(7, None);
    let shadow = |app: &Headless| {
        let scene = app.scene();
        let layers = scene.order().iter().map(|layer| &scene[*layer]);
        let styles = layers.flat_map(|layer| layer.quads.styles());
        let shadows = styles.filter(|style| matches!(style.kind(), QuadKind::Shadow { .. }));
        shadows.map(|style| style.fill.0[3]).max().unwrap_or(0)
    };
    shelf.app.press(middle_of(1));
    shelf.app.advance(1.5);
    let mut last = shadow(&shelf.app);
    assert!(last > 60);
    shelf.app.lift();
    while last > 0 {
        shelf.app.advance(1.0 / 120.0);
        let now = shadow(&shelf.app);
        assert!(last - now < 10, "from {last} to {now} in a frame");
        last = now;
    }
}

#[test]
fn one_finger_at_a_time_takes_a_row() {
    let (items, moves) = (signal((0..7).collect::<Vec<u32>>()), signal(Vec::new()));
    let item = move |index: usize| items.with(|items| items.get(index).copied());
    let rows = list(7, ROW, |_: Signal<usize>| row());
    let rows = rows.keys(item).reorderable(put(items, moves));
    let mut scene = Scene::new();
    mount(&mut scene, rows.fill(), 300.0, 300.0, 1.0);
    let [one, two] = [0, 1].map(Pointer::Touch);
    gestures::finger_down(&mut scene, one, middle_of(0), 0.0);
    gestures::finger_down(&mut scene, two, middle_of(3), 0.0);
    while gestures::fire_long_presses(0.5) {}
    let [x, y] = middle_of(0);
    gestures::finger_move(one, [x, y + 10.0], 0.7);
    gestures::finger_move(two, middle_of(5), 0.8);
    flush::flush(&mut scene, 300.0, 300.0, 1.0);
    gestures::finger_move(one, [x, y + 30.0], 0.9);
    assert_eq!(moves.get(), [(1, 2)]);
}

#[test]
fn an_item_that_is_deleted_leaves_the_finger() {
    let mut shelf = Shelf::new(5, None);
    shelf.app.press(middle_of(1));
    shelf.app.advance(0.6);
    shelf.app.move_finger([150.0, 120.0], 0.1);
    shelf.items.update(|items| items.retain(|id| *id != 1));
    shelf.app.advance(0.1);
    assert_eq!(shelf.places_of(1), []);
    shelf.app.move_finger([150.0, 200.0], 0.1);
    shelf.app.lift();
    shelf.app.settle();
    assert_eq!(shelf.items.get(), [0, 2, 3, 4]);
    assert_eq!(shelf.top_of(4), 50.0 + 3.0 * ROW);
}

#[test]
fn the_last_item_is_held_while_the_first_is_deleted() {
    let items = signal(vec![0_u32, 1, 2]);
    let mut app = Headless::new(300.0, 400.0, 3.0, move || {
        let build = move |index: Signal<usize>| {
            text(move || items.with(|items| format!("Item {}", items[index.get()])))
        };
        let rows = list(move || items.with(Vec::len), ROW, build);
        let rows = rows.keys(move |index| items.with(|items| items[index]));
        rows.reorderable(put(items, signal(Vec::new()))).fill()
    });
    app.press([150.0, 2.5 * ROW]);
    app.advance(0.6);
    items.update(|items| {
        items.remove(0);
    });
    app.advance(0.5);
    app.move_finger([150.0, 0.5 * ROW], 0.1);
    app.lift();
    app.settle();
    assert_eq!(items.get(), [2, 1]);
}

#[test]
fn an_app_can_keep_some_items_in_their_place() {
    let items = signal(vec![0_u32, 1, 2, 3, 4]);
    let mut app = Headless::new(300.0, 400.0, 3.0, move || {
        let item = move |index: usize| items.with(|items| items.get(index).copied());
        let build = move |index: Signal<usize>| {
            text(move || format!("Item {}", item(index.get()).unwrap_or(0)))
        };
        let put = move |from: usize, to: usize| {
            items.update(|items| {
                let item = items.remove(from);
                items.insert(to.min(2), item);
            });
        };
        let rows = list(move || items.with(Vec::len), ROW, build);
        column()
            .fill()
            .child(rows.keys(item).reorderable(put).fill())
    });
    app.press([150.0, 20.0]);
    app.advance(0.6);
    app.move_finger([150.0, 190.0], 0.2);
    assert_eq!(items.get(), [1, 2, 0, 3, 4], "it goes no farther");
    app.lift();
    app.settle();
    assert_eq!(app.find("Item 0").expect("its row").frame[1], 2.0 * ROW);
}

#[test]
fn a_handle_takes_its_row_at_once() {
    let (items, moves) = (signal((0..50).collect::<Vec<u32>>()), signal(Vec::new()));
    let position = signal(0.0);
    let mut app = Headless::new(300.0, 400.0, 3.0, move || {
        let item = move |index: usize| items.with(|items| items.get(index).copied());
        let build = |_: Signal<usize>| {
            let handle = row().size(40.0, ROW).reorder_handle();
            row().child(row().grow(1.0)).child(handle)
        };
        let rows = list(move || items.with(Vec::len), ROW, build).keys(item);
        let rows = rows.reorderable(put(items, moves));
        rows.position(position).fill()
    });
    app.drag([280.0, 20.0], [280.0, 125.0], 0.3);
    app.settle();
    assert_eq!(items.get()[..4], [1, 2, 0, 3]);
    assert_eq!(position.get(), 0.0);

    app.drag([100.0, 220.0], [100.0, 100.0], 0.3);
    app.settle();
    assert_eq!(items.get()[..4], [1, 2, 0, 3]);
    assert!(position.get() > 100.0, "what is beside it scrolls");
}

#[test]
fn screen_readers_move_a_row_without_a_drag() {
    let mut shelf = Shelf::new(4, None);
    shelf.app.act("Item 1", "Move down");
    assert_eq!(shelf.items.get(), [0, 2, 1, 3]);
    shelf.app.settle();
    shelf.app.act("Item 0", "Move up");
    shelf.app.act("Item 3", "Move down");
    assert_eq!(shelf.items.get(), [0, 2, 1, 3], "there is nowhere to go");
    shelf.app.act("Item 3", "Move up");
    assert_eq!(shelf.items.get(), [0, 2, 3, 1]);
}

#[test]
fn a_finger_that_is_not_held_scrolls() {
    let mut shelf = Shelf::new(100, None);
    shelf.app.drag(middle_of(5), middle_of(1), 0.2);
    shelf.app.settle();
    assert!(shelf.position.get() > 100.0);
    assert!(shelf.moves.get().is_empty());
}

#[test]
#[should_panic(expected = "needs `keys`")]
fn a_list_without_keys_is_not_reorderable() {
    let row_of = |_: Signal<usize>| -> Element { row() };
    let rows = move || list(3, ROW, row_of).reorderable(|_, _| {});
    Headless::new(300.0, 400.0, 1.0, rows);
}

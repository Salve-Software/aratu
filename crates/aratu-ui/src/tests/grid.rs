//! Lists whose rows are side by side, as the cells of a grid.

use std::cell::Cell;
use std::rc::Rc;

use super::in_window;
use crate::{
    Board, Element, Headless, Rgba, Signal, Slot, Spring, column, element_ref, list, list_of, row,
    signal, text, variable_list,
};

type Items = Signal<Vec<u32>>;

fn frame(app: &Headless, label: &str) -> [f32; 4] {
    let found = app.find(label);
    found.unwrap_or_else(|| panic!("no {label:?}")).frame
}

fn place(app: &Headless, id: u32) -> [f32; 4] {
    frame(app, &format!("Cell {id}"))
}

fn cell(id: Signal<u32>) -> Element {
    let height = move || 40.0 + (id.get() % 3) as f32 * 10.0;
    let label = move || format!("Cell {}", id.get());
    row().height(height).accessibility_label(label)
}

fn square(id: Signal<u32>) -> Element {
    let label = move || format!("Cell {}", id.get());
    row().aspect_ratio(1.0).accessibility_label(label)
}

fn grid(count: u32) -> (Items, impl Fn() -> Element) {
    let items = signal((0..count).collect::<Vec<u32>>());
    (items, move || list_of(items, |id| *id, cell))
}

#[test]
fn cells_are_side_by_side_and_lines_as_tall_as_the_tallest() {
    let (_, grid) = grid(8);
    let app = Headless::new(320.0, 400.0, 1.0, move || {
        grid().columns(3).gap(10.0).padding(10.0).fill()
    });
    for (id, expected) in [
        (0, [10.0, 10.0, 94.0, 40.0]),
        (1, [114.0, 10.0, 93.0, 50.0]),
        (2, [217.0, 10.0, 93.0, 60.0]),
        (3, [10.0, 80.0, 94.0, 40.0]),
        (7, [114.0, 150.0, 93.0, 50.0]),
    ] {
        assert_eq!(place(&app, id), expected, "cell {id}");
    }
}

#[test]
fn only_the_cells_near_sight_are_there() {
    let position = signal(0.0);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let cell = |index: Signal<usize>| {
            let label = move || format!("Cell {}", index.get());
            column().accessibility_label(label)
        };
        let cells = list(3_000, 50.0, cell).columns(3);
        cells.position(position).fill()
    });
    for (to, first) in [(0.0, 0), (10_000.0, 600), (25_000.0, 1_500), (100.0, 6)] {
        position.set(to);
        app.settle();
        for at in 0..24 {
            let id = first + at;
            let expected = [(at % 3) as f32 * 100.0, (at / 3) as f32 * 50.0, 100.0, 50.0];
            assert_eq!(place(&app, id), expected, "cell {id}");
        }
    }
    position.set(f64::MAX);
    app.settle();
    assert_eq!(position.get(), 1_000.0 * 50.0 - 400.0);
}

#[test]
fn no_more_cells_are_built_at_first_than_are_near_if_they_are_squares() {
    let built = Rc::new(Cell::new(0));
    let count = Rc::clone(&built);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let items = signal((0..900).collect::<Vec<u32>>());
        let count = Rc::clone(&count);
        let cell = move |id: Signal<u32>| {
            count.set(count.get() + 1);
            square(id)
        };
        list_of(items, |id| *id, cell).columns(3).fill()
    });
    app.settle();
    let (in_sight, near) = (4, 2);
    assert_eq!(built.get(), (in_sight + near) * 3);
}

#[test]
fn as_many_columns_come_as_fit() {
    let (_, grid) = grid(30);
    let around = element_ref();
    let mut app = Headless::new(320.0, 400.0, 1.0, move || {
        grid().columns_at_least(100.0).fill().reference(around)
    });
    let columns = |app: &Headless| {
        let tops = (0..12).map(|id| place(app, id)[1]);
        tops.take_while(|top| *top == 0.0).count()
    };
    assert_eq!(columns(&app), 3);
    assert!((place(&app, 1)[2] - 320.0 / 3.0).abs() < 0.51);
    for (width, expected) in [(640.0, 6), (99.0, 1), (430.0, 4)] {
        app.set_size(width, 400.0);
        app.settle();
        assert_eq!(columns(&app), expected, "in {width}");
        let cell = place(&app, 0)[2];
        assert!((cell - width / expected as f32).abs() < 0.51);
    }
}

#[test]
fn the_number_of_columns_may_change() {
    let (_, grid) = grid(30);
    let columns = signal(2_usize);
    let mut app = Headless::new(240.0, 400.0, 1.0, move || grid().columns(columns).fill());
    assert_eq!(place(&app, 3)[..3], [120.0, 50.0, 120.0]);
    columns.set(4);
    app.settle();
    assert_eq!(place(&app, 3)[..3], [180.0, 0.0, 60.0]);
    columns.set(0);
    app.settle();
    assert_eq!(place(&app, 3)[0], 0.0, "there is one at least");
}

#[test]
fn the_gaps_between_cells_may_change() {
    let (_, grid) = grid(30);
    let (gap, across) = (signal(10.0_f32), signal(10.0_f32));
    let mut app = Headless::new(310.0, 400.0, 1.0, move || {
        grid().columns(3).row_gap(gap).column_gap(across).fill()
    });
    assert_eq!(place(&app, 4), [107.0, 70.0, 97.0, 50.0]);
    across.set(5.0);
    app.settle();
    assert_eq!(place(&app, 4), [105.0, 70.0, 100.0, 50.0]);
    gap.set(0.0);
    app.settle();
    assert_eq!(place(&app, 4), [105.0, 60.0, 100.0, 50.0]);
}

#[test]
fn a_square_cell_is_as_tall_as_its_column_is_wide() {
    let items = signal((0..40).collect::<Vec<u32>>());
    let mut app = Headless::new(390.0, 600.0, 3.0, move || {
        let photos = list_of(items, |id| *id, square).columns(3).gap(2.0);
        photos.fill()
    });
    let side = (390.0 - 4.0) / 3.0;
    let [x, y, w, h] = place(&app, 4);
    let expected = [side + 2.0, side + 2.0, side, side];
    for (is, expected) in [x, y, w, h].into_iter().zip(expected) {
        assert!((is - expected).abs() < 0.5, "{is}, not {expected}");
    }
    app.set_size(300.0, 600.0);
    app.settle();
    assert!((place(&app, 4)[1] - (296.0 / 3.0 + 2.0)).abs() < 0.5);
}

#[test]
fn cells_go_on_with_their_items() {
    let (items, grid) = grid(9);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || grid().columns(3).fill());
    items.update(|items| {
        items.remove(1);
    });
    app.settle();
    assert_eq!(place(&app, 2)[..2], [100.0, 0.0]);
    assert_eq!(place(&app, 3)[..2], [200.0, 0.0]);
    assert_eq!(place(&app, 4)[0], 0.0);
    items.update(|items| items.insert(0, 20));
    app.settle();
    assert_eq!(place(&app, 20)[..2], [0.0, 0.0]);
    assert_eq!(place(&app, 3)[0], 0.0);
    assert_eq!(place(&app, 8)[..2], [200.0, 120.0]);
}

#[test]
fn heights_that_are_told_are_of_cells() {
    let app = Headless::new(300.0, 400.0, 1.0, || {
        let cell = |index: Signal<usize>| {
            let name = text(move || format!("Cell {}", index.get()));
            row().child(name)
        };
        let cells = variable_list(vec![20.0, 50.0, 30.0, 30.0], cell);
        cells.columns(2).row_gap(5.0).fill()
    });
    assert_eq!(place(&app, 2)[..2], [0.0, 55.0]);
    assert_eq!(place(&app, 3)[..2], [150.0, 55.0]);
}

#[test]
fn a_cell_goes_to_its_new_place_across_and_down_at_once() {
    let items = signal((0..9).collect::<Vec<u32>>());
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let cell = |id| square(id).animate_layout(Spring::new(2.0, 1.0));
        list_of(items, |id| *id, cell).columns(3).fill()
    });
    items.update(|items| {
        items.remove(0);
    });
    let mut before = [place(&app, 3), place(&app, 1)].map(|[x, y, ..]| [x, y]);
    assert_eq!(before, [[0.0, 100.0], [100.0, 0.0]]);
    for step in 0..240 {
        app.advance(1.0 / 120.0);
        let now = [place(&app, 3), place(&app, 1)].map(|[x, y, ..]| [x, y]);
        for (now, before) in now.into_iter().zip(before) {
            let gone = (now[0] - before[0]).hypot(now[1] - before[1]);
            assert!(gone < 14.0, "{gone} points in step {step}");
        }
        assert!(now[0][0] >= before[0][0] && now[0][1] <= before[0][1]);
        before = now;
    }
    assert_eq!(before, [[200.0, 0.0], [0.0, 0.0]]);
}

#[test]
fn a_grid_from_right_to_left_begins_at_the_right() {
    let (_, grid) = grid(9);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || grid().columns(3).fill());
    Headless::set_right_to_left(true);
    app.settle();
    assert_eq!(place(&app, 0)[..2], [200.0, 0.0]);
    assert_eq!(place(&app, 5)[..2], [0.0, 60.0]);
}

#[test]
fn a_grid_that_scrolls_sideways_fills_its_height() {
    let app = Headless::new(300.0, 210.0, 1.0, || {
        let cell = |index: Signal<usize>| {
            column().accessibility_label(move || format!("Cell {}", index.get()))
        };
        let cells = list(100, 80.0, cell).horizontal();
        cells.columns(2).gap(10.0).fill()
    });
    assert_eq!(place(&app, 0), [0.0, 0.0, 80.0, 100.0]);
    assert_eq!(place(&app, 1), [0.0, 110.0, 80.0, 100.0]);
    assert_eq!(place(&app, 2), [90.0, 0.0, 80.0, 100.0]);
}

fn photos(count: u32) -> (Headless, Items) {
    photos_in(column, count)
}

fn photos_in(around: fn() -> Element, count: u32) -> (Headless, Items) {
    let items = signal((0..count).collect::<Vec<u32>>());
    let app = Headless::new(300.0, 400.0, 1.0, move || {
        let photos = list_of(items, |id| *id, square).columns(3);
        let photos = photos.reorderable(move |from, to| items.move_item(from, to));
        around().fill().child(photos.fill())
    });
    (app, items)
}

fn middle_of(cell: usize) -> [f32; 2] {
    [cell % 3, cell / 3].map(|at| 100.0 * at as f32 + 50.0)
}

#[test]
fn a_cell_that_is_held_goes_where_the_finger_takes_it() {
    let (mut app, items) = photos(8);
    app.drag_held(middle_of(0), middle_of(4), 0.4);
    assert_eq!(items.get(), [1, 2, 3, 4, 0, 5, 6, 7]);
    app.settle();
    assert_eq!(place(&app, 0)[..2], [100.0, 100.0]);
    assert_eq!(place(&app, 3)[..2], [200.0, 0.0]);

    app.drag_held(middle_of(4), [280.0, 390.0], 0.4);
    assert_eq!(
        items.get().last(),
        Some(&0),
        "past the last one it is the last"
    );
    app.settle();
    app.drag_held(middle_of(7), [-20.0, 10.0], 0.4);
    assert_eq!(items.get()[0], 0);
}

#[test]
fn a_finger_that_trembles_between_two_cells_keeps_its_place() {
    let (mut app, items) = photos(9);
    let [x, y] = middle_of(0);
    app.press([x, y]);
    app.advance(0.6);
    app.move_finger([x + 57.0, y], 0.1);
    assert_eq!(items.get()[0], 0);
    app.move_finger([x + 63.0, y], 0.1);
    assert_eq!(items.get()[..3], [1, 0, 2]);
    app.move_finger([x + 43.0, y], 0.1);
    assert_eq!(items.get()[..3], [1, 0, 2]);
    app.move_finger([x + 37.0, y], 0.1);
    assert_eq!(items.get()[..3], [0, 1, 2]);
}

#[test]
fn near_the_end_of_a_grid_it_scrolls_with_a_cell_in_the_hand() {
    let (mut app, items) = photos(60);
    app.press(middle_of(1));
    app.advance(0.6);
    app.move_finger([150.0, 390.0], 0.3);
    app.advance(5.0);
    app.lift();
    app.settle();
    assert_eq!(items.get()[58], 1);
    let [x, y, ..] = place(&app, 1);
    assert_eq!([x, y], [100.0, 300.0]);
}

#[test]
fn a_cell_goes_from_right_to_left_too() {
    expect_a_cell_to_go_to_the_left(true, column);
    expect_a_cell_to_go_to_the_left(false, || column().right_to_left());
}

fn expect_a_cell_to_go_to_the_left(is_app_mirrored: bool, around: fn() -> Element) {
    let (mut app, items) = photos_in(around, 9);
    Headless::set_right_to_left(is_app_mirrored);
    app.settle();
    let mirrored = |[x, y]: [f32; 2]| [300.0 - x, y];
    app.drag_held(mirrored(middle_of(0)), mirrored(middle_of(4)), 0.4);
    assert_eq!(items.get(), [1, 2, 3, 4, 0, 5, 6, 7, 8]);
    app.settle();
    assert_eq!(place(&app, 0)[..2], [100.0, 100.0]);
    app.act("Cell 0", "Move left");
    assert_eq!(items.get()[5], 0);
}

#[test]
fn a_cell_lands_without_a_jump_where_its_margins_leave_it() {
    let items = signal((0..9).collect::<Vec<u32>>());
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let cell = |id: Signal<u32>| {
            let mark = row().size(10.0, 10.0).background(move || mark(id.get()));
            row().height(70.0).margin(8.0).child(mark)
        };
        let cells = list_of(items, |id| *id, cell).columns(3);
        cells
            .reorderable(move |from, to| items.move_item(from, to))
            .fill()
    });
    app.press([50.0, 40.0]);
    app.advance(0.6);
    app.move_finger([170.0, 150.0], 0.3);
    app.lift();
    let mut before = mark_of(&app, 0);
    for step in 0..120 {
        app.advance(1.0 / 120.0);
        let now = mark_of(&app, 0);
        let gone = (now[0] - before[0]).hypot(now[1] - before[1]);
        assert!(gone < 3.0, "{gone} points in step {step}");
        before = now;
    }
    assert_eq!(before, [108.0, 94.0]);
}

fn mark(id: u32) -> Rgba {
    Rgba::rgb(200, id as u8, 0)
}

fn mark_of(app: &Headless, id: u32) -> [f32; 2] {
    let scene = app.scene();
    let layers = scene.order().iter().map(|layer| &scene[*layer]);
    let mut places = layers.flat_map(|layer| {
        let quads = layer.quads.rects().iter().zip(layer.quads.styles());
        let own = quads.filter(move |(rect, style)| rect.w > 0.0 && style.fill == mark(id));
        let seen = own.filter(|_| layer.opacity() > 0.0);
        seen.map(|(rect, _)| in_window(layer, *rect))
    });
    let place = places.next().expect("a mark");
    assert!(places.next().is_none(), "it is seen once");
    [place.x, place.y]
}

#[test]
fn a_card_of_a_board_goes_into_a_grid() {
    let lists = [(0..4).collect::<Vec<u32>>(), (10..15).collect()].map(signal);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let board = Board::new(move |from: Slot<usize>, to: Slot<usize>| {
            let mut moved = 0;
            lists[from.list].update(|items| moved = items.remove(from.index));
            lists[to.list].update(|items| items.insert(to.index, moved));
        });
        let rows = list_of(lists[0], |id| *id, cell).reorderable_on(board, 0);
        let cells = list_of(lists[1], |id| *id, square).columns(3);
        let cells = cells.reorderable_on(board, 1);
        column()
            .fill()
            .child(rows.height(200.0))
            .child(cells.height(200.0))
    });
    app.drag_held([20.0, 60.0], [150.0, 250.0], 0.4);
    app.settle();
    assert_eq!(lists[1].get(), [10, 1, 11, 12, 13, 14]);
    assert_eq!(place(&app, 1)[..3], [100.0, 200.0, 100.0]);

    app.drag_held([50.0, 250.0], [100.0, 10.0], 0.4);
    app.settle();
    assert_eq!(lists[0].get()[0], 10);
    assert_eq!(place(&app, 10)[2], 300.0, "it is as wide as a row there");
}

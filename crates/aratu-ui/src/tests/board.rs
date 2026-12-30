//! Rows that go from one list to another.

mod random;

use std::time::Duration;

use aratu_layout::Align;
use aratu_scene::{Layer, Rect, Rgba, Scene};
use aratu_shell::Pointer;

use super::in_window;
use crate::host::{flush, gestures};
use crate::{
    Board, Element, Headless, Signal, Slot, after, column, element_ref, horizontal_scroll, list_of,
    mount, row, show, signal, text,
};

const CARD: f32 = 40.0;
const COLUMN: f32 = 100.0;
const TOP: f32 = 50.0;
const FRAME: f64 = 1.0 / 120.0;
const FINGER: Pointer = Pointer::Touch(0);

type Cards = Signal<Vec<u32>>;
type Moves = Signal<Vec<(Slot<usize>, Slot<usize>)>>;
type Put = fn([Cards; 3], Slot<usize>, Slot<usize>);
type Arrange = fn([Element; 3]) -> Element;

fn mark(id: u32) -> Rgba {
    Rgba::rgb(200, id as u8, 0)
}

fn slot(list: usize, index: usize) -> Slot<usize> {
    Slot { list, index }
}

fn card(id: Signal<u32>) -> Element {
    let mark = row().size(10.0, 10.0).background(move || mark(id.get()));
    let name = text(move || format!("Card {}", id.get())).font_size(12.0);
    row().height(CARD).child(mark).child(name)
}

fn put(columns: [Cards; 3], from: Slot<usize>, to: Slot<usize>) {
    let mut card = None;
    columns[from.list].update(|cards| card = Some(cards.remove(from.index)));
    let card = card.expect("a card");
    columns[to.list].update(|cards| cards.insert(to.index, card));
}

struct Kanban {
    app: Headless,
    columns: [Cards; 3],
    moves: Moves,
    board: Board<usize>,
    positions: [Signal<f64>; 3],
    clock: f64,
}

struct Plan {
    cards: [Vec<u32>; 3],
    put: Put,
    arrange: Arrange,
    card: fn(Signal<u32>) -> Element,
}

impl Default for Plan {
    // Three columns side by side, of which the last has no cards.
    fn default() -> Self {
        Self {
            cards: [(0..5).collect(), (10..13).collect(), Vec::new()],
            put,
            arrange: |lists| {
                let lists = lists.map(|list| list.width(COLUMN));
                row().align(Align::Stretch).children(lists)
            },
            card,
        }
    }
}

impl Kanban {
    fn new() -> Self {
        Self::of(Plan::default())
    }

    fn of(plan: Plan) -> Self {
        let columns = plan.cards.map(signal);
        let positions = [0.0; 3].map(signal);
        let moves: Moves = signal(Vec::new());
        let boards = signal(None);
        let app = Headless::new(300.0, 400.0, 3.0, move || {
            let board = Board::new(move |from: Slot<usize>, to: Slot<usize>| {
                moves.update(|moves| moves.push((from, to)));
                (plan.put)(columns, from, to);
            });
            boards.update(|kept| *kept = Some(board));
            let lists = [0, 1, 2].map(|list| {
                let rows = list_of(columns[list], |id| *id, plan.card);
                let rows = rows.reorderable_on(board, list);
                rows.position(positions[list])
            });
            let header = row().height(TOP).shrink(0.0);
            let lists = (plan.arrange)(lists).flex(1.0);
            column().fill().child(header).child(lists)
        });
        let board = boards.with(|board| *board).expect("a board");
        Self {
            app,
            columns,
            moves,
            board,
            positions,
            clock: 0.0,
        }
    }

    fn cards(&self) -> [Vec<u32>; 3] {
        self.columns.map(Signal::get)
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

    fn scale_of(&self, id: u32) -> f32 {
        let scene = self.app.scene();
        let mut layers = scene.order().iter().map(|layer| &scene[*layer]);
        let shows = |layer: &&Layer| {
            let mut fills = layer.quads.styles().iter().map(|style| style.fill);
            layer.opacity() > 0.0 && fills.any(|fill| fill == mark(id))
        };
        let transform = layers.find(shows).map(|layer| layer.placement().transform);
        transform.map_or(1.0, |transform| transform.matrix[0])
    }

    #[track_caller]
    fn corner_of(&self, id: u32) -> [f32; 2] {
        let places = self.places_of(id);
        assert_eq!(places.len(), 1, "card {id} is seen once: {places:?}");
        [places[0].x, places[0].y]
    }

    fn hold(&mut self, at: [f32; 2]) {
        self.app.press(at);
        self.advance(0.6);
    }

    fn advance(&mut self, seconds: f64) {
        self.app.advance(seconds);
        self.clock += seconds;
    }

    // In one frame, where `move_finger` takes two.
    fn put_finger(&mut self, at: [f32; 2]) {
        gestures::finger_move(FINGER, at, self.clock);
        self.advance(FRAME);
    }

    // In half a second, and looks in every frame whether the card is there once, and under the finger.
    #[track_caller]
    fn go(&mut self, id: u32, [from, to]: [[f32; 2]; 2]) {
        let start = self.corner_of(id);
        for step in 1..=60 {
            let part = step as f32 / 60.0;
            let at = [0, 1].map(|side| from[side] + (to[side] - from[side]) * part);
            self.put_finger(at);
            let corner = self.corner_of(id);
            for side in 0..2 {
                let gone = corner[side] - start[side] - (at[side] - from[side]);
                assert!(gone.abs() < 2.0, "it is off by {gone} at step {step}");
            }
        }
    }

    fn lift(&mut self, at: [f32; 2]) {
        gestures::finger_up(self.app.scene(), FINGER, at, self.clock);
    }

    #[track_caller]
    fn is_in_order(&mut self) {
        self.app.settle();
        for (list, cards) in self.cards().into_iter().enumerate() {
            for (index, id) in cards.into_iter().enumerate() {
                assert_eq!(self.corner_of(id), corner_at(list, index), "card {id}");
            }
        }
    }
}

fn corner_at(list: usize, index: usize) -> [f32; 2] {
    [COLUMN * list as f32, TOP + CARD * index as f32]
}

fn middle_of(list: usize, index: usize) -> [f32; 2] {
    let [x, y] = corner_at(list, index);
    [x + COLUMN / 2.0, y + CARD / 2.0]
}

#[test]
fn a_card_goes_into_another_list() {
    let mut kanban = Kanban::new();
    kanban.app.drag_held(middle_of(0, 1), middle_of(1, 1), 0.4);
    let after = [vec![0, 2, 3, 4], vec![10, 1, 11, 12], vec![]];
    assert_eq!(kanban.cards(), after);
    assert_eq!(kanban.moves.get(), [(slot(0, 1), slot(1, 1))]);
    kanban.is_in_order();
}

#[test]
fn it_is_under_the_finger_in_every_frame_on_its_way() {
    let mut kanban = Kanban::new();
    let (from, to) = (middle_of(0, 1), middle_of(2, 0));
    kanban.hold(from);
    kanban.go(1, [from, to]);
    assert_eq!(kanban.cards()[2], [1]);
    let mut lists = kanban.moves.get();
    lists.retain(|(from, to)| from.list != to.list);
    let lists = lists.into_iter().map(|(from, to)| [from.list, to.list]);
    assert_eq!(lists.collect::<Vec<_>>(), [[0, 1], [1, 2]]);
    kanban.lift(to);
    kanban.is_in_order();
}

#[test]
fn it_comes_in_before_the_rows_that_are_mostly_under_it() {
    for (down, index) in [(-300.0, 0), (19.0, 0), (21.0, 1), (61.0, 2), (300.0, 3)] {
        let mut kanban = Kanban::new();
        let [x, y] = middle_of(0, 0);
        kanban.hold([x, y]);
        kanban.put_finger([x + COLUMN, y + down]);
        assert_eq!(
            kanban.cards()[1].iter().position(|id| *id == 0),
            Some(index)
        );
        kanban.lift([x + COLUMN, y + down]);
        kanban.is_in_order();
    }
}

#[test]
fn it_goes_back_and_forth_between_two_lists_only_past_the_middle() {
    let mut kanban = Kanban::new();
    let [x, y] = middle_of(0, 0);
    kanban.hold([x, y]);
    for step in 0..40 {
        let trembles = if step % 2 == 0 { 3.0 } else { -3.0 };
        kanban.put_finger([x + COLUMN / 2.0 + trembles, y]);
    }
    assert_eq!(kanban.moves.get(), []);
    kanban.put_finger([x + COLUMN / 2.0 + 13.0, y]);
    for step in 0..40 {
        let trembles = if step % 2 == 0 { 3.0 } else { -3.0 };
        kanban.put_finger([x + COLUMN / 2.0 + trembles, y]);
    }
    assert_eq!(kanban.moves.get().len(), 1);
}

#[test]
fn the_list_under_the_card_can_light_up() {
    let mut kanban = Kanban::new();
    let board = kanban.board;
    assert_eq!(board.held_over(), None);
    kanban.hold(middle_of(0, 1));
    assert_eq!(board.held_over(), Some(0));
    kanban.put_finger(middle_of(2, 3));
    assert_eq!(board.held_over(), Some(2));
    kanban.lift(middle_of(2, 3));
    assert_eq!(board.held_over(), None, "while it lands");
    kanban.app.settle();
    assert_eq!(board.held_over(), None);
}

#[test]
fn lists_can_be_one_above_the_other() {
    let arrange: Arrange = |lists| column().children(lists.map(|list| list.flex(1.0)));
    let mut kanban = Kanban::of(Plan {
        arrange,
        cards: [vec![0, 1], vec![10, 11], vec![]],
        ..Plan::default()
    });
    let (from, to) = ([150.0, 70.0], [150.0, 350.0]);
    kanban.hold(from);
    kanban.go(0, [from, to]);
    assert_eq!(kanban.cards(), [vec![1], vec![10, 11], vec![0]]);
    kanban.lift(to);
    kanban.app.settle();
    let third = TOP + 2.0 * (400.0 - TOP) / 3.0;
    assert!((kanban.corner_of(0)[1] - third).abs() < 0.5);
}

const WIDE: f32 = 200.0;

fn wide(lists: [Element; 3]) -> Element {
    let lists = lists.map(|list| list.width(WIDE).shrink(0.0));
    let board = horizontal_scroll().align(Align::Stretch);
    board.children(lists)
}

#[test]
fn a_board_scrolls_as_the_finger_comes_near_its_edge() {
    let mut kanban = Kanban::of(Plan {
        arrange: wide,
        ..Plan::default()
    });
    let (from, edge) = ([100.0, 70.0], [290.0, 95.0]);
    kanban.hold(from);
    kanban.go(0, [from, edge]);
    for _ in 0..180 {
        kanban.put_finger(edge);
        let [x, _] = kanban.corner_of(0);
        assert!((x - 190.0).abs() < 1.0, "it stays under the finger: {x}");
    }
    assert_eq!(
        kanban.cards(),
        [vec![1, 2, 3, 4], vec![10, 11, 12], vec![0]]
    );
    let left = [10.0, 95.0];
    kanban.go(0, [edge, left]);
    for _ in 0..240 {
        kanban.put_finger(left);
    }
    assert_eq!(kanban.cards()[0].iter().position(|id| *id == 0), Some(1));
    kanban.lift(left);
    kanban.app.settle();
    assert_eq!(kanban.corner_of(0), [0.0, TOP + CARD]);
}

#[test]
fn a_card_that_is_lifted_near_an_edge_waits_for_the_finger_to_go_there() {
    let mut kanban = Kanban::of(Plan {
        arrange: wide,
        ..Plan::default()
    });
    kanban.hold([280.0, 70.0]);
    kanban.advance(1.0);
    kanban.put_finger([276.0, 74.0]);
    kanban.advance(1.0);
    assert_eq!(kanban.corner_of(1), [0.0, TOP + CARD], "nothing scrolls");
    kanban.put_finger([290.0, 74.0]);
    kanban.advance(0.2);
    assert!(kanban.places_of(1).iter().all(|place| place.x < 0.0));
}

#[test]
fn a_board_of_pages_turns_them_one_after_the_other() {
    let arrange: Arrange = |lists| {
        let lists = lists.map(|list| list.width(300.0).shrink(0.0));
        let pages = horizontal_scroll().paged().align(Align::Stretch);
        pages.children(lists)
    };
    let mut kanban = Kanban::of(Plan {
        arrange,
        ..Plan::default()
    });
    let (from, edge) = ([150.0, 70.0], [290.0, 70.0]);
    kanban.hold(from);
    kanban.go(0, [from, edge]);
    kanban.advance(0.9);
    assert_eq!(kanban.cards()[1], [0, 10, 11, 12]);
    kanban.lift(edge);
    kanban.app.settle();
    assert_eq!(kanban.corner_of(0), [0.0, TOP]);
    assert_eq!(kanban.corner_of(10), [0.0, TOP + CARD], "the page is whole");
}

#[test]
fn it_lands_right_while_a_page_still_turns() {
    let arrange: Arrange = |lists| {
        let lists = lists.map(|list| list.width(300.0).shrink(0.0));
        let pages = horizontal_scroll().paged().align(Align::Stretch);
        pages.children(lists)
    };
    let mut kanban = Kanban::of(Plan {
        arrange,
        ..Plan::default()
    });
    let (from, edge) = ([150.0, 70.0], [290.0, 70.0]);
    kanban.hold(from);
    kanban.go(0, [from, edge]);
    while kanban.cards()[1].len() < 4 {
        kanban.advance(FRAME);
    }
    kanban.lift(edge);
    let mut before = kanban.corner_of(0);
    for _ in 0..240 {
        kanban.advance(FRAME);
        let now = kanban.corner_of(0);
        assert!(
            (now[0] - before[0]).abs() < 12.0,
            "from {before:?} to {now:?}"
        );
        before = now;
    }
    assert_eq!(before, [0.0, TOP]);
}

// As two lists of a database, of which one hears of a change before the other.
fn put_later(columns: [Cards; 3], from: Slot<usize>, to: Slot<usize>) {
    let mut card = None;
    columns[from.list].update(|cards| card = Some(cards.remove(from.index)));
    let card = card.expect("a card");
    after(Duration::from_millis(50), move || {
        columns[to.list].update(|cards| cards.insert(to.index, card));
    });
}

#[test]
fn a_list_that_hears_late_of_a_card_gets_it_all_the_same() {
    let mut kanban = Kanban::of(Plan {
        put: put_later,
        ..Plan::default()
    });
    let (from, to) = (middle_of(0, 1), middle_of(1, 1));
    kanban.hold(from);
    kanban.go(1, [from, to]);
    kanban.advance(0.1);
    assert_eq!(kanban.cards()[1], [10, 1, 11, 12]);
    kanban.go(1, [to, middle_of(1, 3)]);
    kanban.advance(0.1);
    kanban.lift(middle_of(1, 3));
    kanban.is_in_order();
    assert_eq!(kanban.moves.get().len(), 3);
}

#[test]
fn a_card_that_is_let_go_before_its_list_has_it_waits_and_lands() {
    let mut kanban = Kanban::of(Plan {
        put: put_later,
        ..Plan::default()
    });
    kanban.hold(middle_of(0, 1));
    let to = middle_of(1, 1);
    kanban.put_finger(to);
    kanban.put_finger(to);
    kanban.lift(to);
    for _ in 0..120 {
        kanban.advance(FRAME);
        kanban.corner_of(1);
    }
    kanban.is_in_order();
}

#[test]
fn a_card_that_is_deleted_leaves_the_finger() {
    let mut kanban = Kanban::new();
    kanban.hold(middle_of(0, 1));
    kanban.put_finger(middle_of(1, 1));
    kanban.columns[1].retain(|id| *id != 1);
    kanban.advance(0.5);
    assert_eq!(kanban.places_of(1), []);
    kanban.put_finger(middle_of(2, 1));
    kanban.lift(middle_of(2, 1));
    kanban.is_in_order();

    kanban.app.drag_held(middle_of(0, 0), middle_of(2, 0), 0.3);
    assert_eq!(kanban.cards()[2], [0], "the board takes the next one");
}

#[test]
fn a_list_may_put_it_where_nobody_sees_it() {
    let put: Put = |columns, from, to| {
        put(columns, from, to);
        columns[to.list].update(|cards| cards.sort_unstable());
    };
    let mut kanban = Kanban::of(Plan {
        cards: [vec![200, 201], (10..60).collect(), Vec::new()],
        put,
        ..Plan::default()
    });
    let (from, beside) = (middle_of(0, 0), middle_of(1, 0));
    kanban.hold(from);
    kanban.go(200, [from, beside]);
    kanban.advance(0.4);
    assert_eq!(kanban.cards()[1].last(), Some(&200));
    kanban.go(200, [beside, middle_of(2, 0)]);
    assert_eq!(kanban.cards()[2], [200]);
    kanban.lift(middle_of(2, 0));
    kanban.app.settle();
    assert_eq!(kanban.corner_of(200), corner_at(2, 0));
}

#[test]
fn one_card_at_a_time_is_held() {
    let columns = [vec![0, 1], vec![10, 11], Vec::new()].map(signal);
    let board = Board::new(move |from, to| put(columns, from, to));
    let lists = [0, 1, 2].map(|list| {
        let rows = list_of(columns[list], |id| *id, card).reorderable_on(board, list);
        rows.width(COLUMN).height(300.0)
    });
    let mut scene = Scene::new();
    mount(&mut scene, row().children(lists), 300.0, 300.0, 1.0);
    let [one, two] = [0, 1].map(Pointer::Touch);
    gestures::finger_down(&mut scene, one, [50.0, 20.0], 0.0);
    gestures::finger_down(&mut scene, two, [150.0, 20.0], 0.0);
    while gestures::fire_long_presses(0.5) {}
    flush::flush(&mut scene, 300.0, 300.0, 1.0);
    gestures::finger_move(two, [250.0, 20.0], 0.6);
    gestures::finger_move(one, [50.0, 55.0], 0.7);
    flush::flush(&mut scene, 300.0, 300.0, 1.0);
    let cards = columns.map(Signal::get);
    assert_eq!(cards, [vec![1, 0], vec![10, 11], vec![]]);
}

#[test]
fn a_list_that_goes_with_its_last_card_does_not_take_the_card_along() {
    let columns = [vec![0], vec![10], Vec::new()].map(signal);
    let mut app = Headless::new(300.0, 400.0, 3.0, move || {
        let board = Board::new(move |from, to| put(columns, from, to));
        let lists = [0, 1, 2].map(|list| {
            let cards = columns[list];
            let is_there = move || list == 2 || cards.with(|cards| !cards.is_empty());
            let rows = show(is_there, move || {
                let rows = list_of(cards, |id| *id, card).reorderable_on(board, list);
                rows.width(COLUMN).height(200.0)
            });
            row().width(COLUMN).child(rows)
        });
        row().children(lists)
    });
    app.press([50.0, 20.0]);
    app.advance(0.6);
    app.move_finger([150.0, 20.0], 0.2);
    assert_eq!(columns.map(Signal::get), [vec![], vec![0, 10], vec![]]);
    app.move_finger([250.0, 20.0], 0.2);
    app.lift();
    app.settle();
    assert_eq!(columns.map(Signal::get), [vec![], vec![10], vec![0]]);
}

#[test]
fn a_handle_takes_a_card_to_another_list_at_once() {
    let mut kanban = Kanban::of(Plan {
        card: |id| card(id).child(row().size(20.0, CARD).reorder_handle()),
        ..Plan::default()
    });
    let name = kanban.app.find("Card 1").expect("a card").frame;
    let grip = [name[0] + name[2] + 5.0, middle_of(0, 1)[1]];
    kanban.app.drag(grip, [grip[0] + COLUMN, grip[1]], 0.3);
    assert_eq!(kanban.cards()[1], [10, 1, 11, 12]);
    kanban.is_in_order();
}

#[test]
fn a_screen_reader_moves_a_card_into_the_list_beside_it() {
    let mut kanban = Kanban::new();
    kanban.app.act("Card 4", "Move to the next list");
    assert_eq!(kanban.cards()[1], [10, 11, 12, 4], "at its end");
    kanban.app.settle();
    kanban.app.act("Card 10", "Move to the next list");
    kanban.app.settle();
    kanban.app.act("Card 11", "Move to the previous list");
    kanban.app.settle();
    let after = [vec![11, 0, 1, 2, 3], vec![12, 4], vec![10]];
    assert_eq!(kanban.cards(), after);
    kanban.app.act("Card 10", "Move to the next list");
    kanban.app.act("Card 0", "Move to the previous list");
    assert_eq!(kanban.cards(), after, "there is none");
    kanban.app.act("Card 0", "Move up");
    assert_eq!(kanban.cards()[0], [0, 11, 1, 2, 3]);
}

#[test]
fn a_card_takes_the_width_of_the_list_that_it_comes_to() {
    let arrange: Arrange = |lists| {
        let [first, second, third] = lists;
        let lists = [first.width(160.0), second.width(80.0), third.width(60.0)];
        row().align(Align::Stretch).children(lists)
    };
    let mut kanban = Kanban::of(Plan {
        arrange,
        card: |id| {
            let mark = row().background(move || mark(id.get())).flex(1.0);
            row().align(Align::Stretch).height(CARD).child(mark)
        },
        ..Plan::default()
    });
    kanban.hold([120.0, 110.0]);
    assert_eq!(kanban.places_of(1)[0].w, 160.0);
    kanban.put_finger([240.0, 110.0]);
    kanban.put_finger([240.0, 111.0]);
    assert_eq!(kanban.cards()[1], [10, 1, 11, 12]);
    let place = kanban.places_of(1)[0];
    assert_eq!(place.w, 80.0);
    assert!(
        (180.0..=200.0).contains(&place.x),
        "it stays under the finger: {place:?}"
    );
    kanban.lift([240.0, 111.0]);
    kanban.app.settle();
    let place = kanban.places_of(1)[0];
    assert_eq!([place.x, place.y, place.w], [160.0, TOP + CARD, 80.0]);
}

// The same use of an app that runs from right to left, by a finger on the other side.
#[test]
fn a_board_works_from_right_to_left() {
    let mut kanban = Kanban::of(Plan {
        arrange: wide,
        ..Plan::default()
    });
    Headless::set_right_to_left(true);
    kanban.app.settle();
    assert_eq!(kanban.corner_of(0), [290.0, TOP]);
    let mirrored = |[x, y]: [f32; 2]| [300.0 - x, y];
    let (from, edge) = (mirrored([100.0, 70.0]), mirrored([290.0, 70.0]));
    kanban.hold(from);
    kanban.go(0, [from, edge]);
    for _ in 0..180 {
        kanban.put_finger(edge);
        let [x, _] = kanban.corner_of(0);
        assert!((x - 100.0).abs() < 1.0, "it stays under the finger: {x}");
    }
    assert_eq!(kanban.cards()[2], [0]);
    let back = mirrored([10.0, 70.0]);
    kanban.go(0, [edge, back]);
    kanban.put_finger(back);
    kanban.advance(2.0);
    kanban.lift(back);
    kanban.app.settle();
    assert_eq!(kanban.cards()[0], [0, 1, 2, 3, 4]);
    assert_eq!(kanban.corner_of(0), [290.0, TOP]);
}

#[test]
fn a_card_that_is_let_go_over_a_zone_goes_into_it() {
    const TRASH: usize = 7;
    let columns = [vec![0, 1, 2], vec![10], Vec::new()].map(signal);
    let told: Moves = signal(Vec::new());
    let boards = signal(None);
    let mut app = Headless::new(300.0, 400.0, 3.0, move || {
        let board = Board::new(move |from: Slot<usize>, to: Slot<usize>| {
            told.update(|told| told.push((from, to)));
            if to.list == TRASH {
                columns[from.list].retain(|id| *id != 2);
            } else {
                put(columns, from, to);
            }
        });
        boards.update(|kept| *kept = Some(board));
        let lists = [0, 1, 2].map(|list| {
            let rows = list_of(columns[list], |id| *id, card).reorderable_on(board, list);
            rows.width(COLUMN).height(300.0)
        });
        let trash = row().width(300.0).height(60.0).drop_zone(board, TRASH);
        let place = element_ref();
        let trash = trash.reference(place);
        column().child(row().children(lists)).child(trash)
    });
    let board = boards.with(|board| *board).expect("a board");
    let drag = |app: &mut Headless| {
        app.press([50.0, 60.0]);
        app.advance(0.6);
        app.move_finger([50.0, 330.0], 0.2);
    };
    drag(&mut app);
    assert_eq!(board.held_over(), Some(TRASH));
    let below = [0, 2, 1];
    assert_eq!(columns[0].get(), below, "it has a place until it is let go");
    app.move_finger([50.0, 250.0], 0.2);
    assert_eq!(board.held_over(), Some(0));
    app.lift();
    app.settle();
    assert_eq!(columns[0].get(), below);

    drag(&mut app);
    app.lift();
    assert_eq!(told.get().last(), Some(&(slot(0, 2), slot(TRASH, 0))));
    app.advance(0.05);
    let is_seen = |app: &Headless| {
        let layers = app.scene().order().iter().map(|layer| &app.scene()[*layer]);
        let mut shown = layers.filter(|layer| layer.opacity() > 0.0);
        shown.any(|layer| {
            layer
                .quads
                .styles()
                .iter()
                .any(|style| style.fill == mark(2))
        })
    };
    assert!(is_seen(&app), "it is on its way into the zone");
    app.advance(1.0);
    assert!(!is_seen(&app));
    assert_eq!(columns.map(Signal::get), [vec![0, 1], vec![10], vec![]]);

    drag(&mut app);
    app.move_finger([150.0, 20.0], 0.2);
    app.lift();
    app.settle();
    assert_eq!(columns.map(Signal::get), [vec![0], vec![1, 10], vec![]]);
}

#[test]
fn a_zone_whose_app_keeps_the_card_gives_it_back() {
    let cards = signal(vec![0_u32, 1, 2]);
    let mut app = Headless::new(300.0, 400.0, 3.0, move || {
        let board = Board::new(move |from: Slot<bool>, to: Slot<bool>| {
            if to.list {
                cards.move_item(from.index, to.index);
            }
        });
        let list = list_of(cards, |id| *id, card).reorderable_on(board, true);
        let zone = row().width(300.0).height(60.0).drop_zone(board, false);
        column().child(list.height(300.0)).child(zone)
    });
    app.drag_held([50.0, 60.0], [150.0, 330.0], 0.3);
    app.advance(0.1);
    assert!(app.find("Card 1").is_none(), "it goes into the zone");
    app.settle();
    let place = app.find("Card 1").expect("a card").frame[1];
    assert_eq!(place, 2.0 * CARD, "where it was on its way there");
}

struct Stages {
    app: Headless,
    order: Signal<Vec<usize>>,
    cards: [Cards; 5],
}

// The columns are rows themselves, of a list from left to right that builds only those near sight.
fn columns_to_order() -> Stages {
    let order = signal((0..5).collect::<Vec<usize>>());
    let cards = [0, 1, 2, 3, 4].map(|stage| signal(vec![stage * 10, stage * 10 + 1]));
    let app = Headless::new(300.0, 400.0, 3.0, move || {
        let board = Board::new(move |from: Slot<usize>, to: Slot<usize>| {
            let mut card = None;
            cards[from.list].update(|cards| card = Some(cards.remove(from.index)));
            let card = card.expect("a card");
            cards[to.list].update(|cards| cards.insert(to.index, card));
        });
        let column = move |stage: Signal<usize>| {
            let stage = stage.get_untracked();
            let name = text(format!("Stage {stage}")).font_size(12.0);
            let header = row().height(TOP).shrink(0.0).child(name);
            let rows = list_of(cards[stage], |id| *id, card).reorderable_on(board, stage);
            let header = header.reorder_handle();
            column().width(120.0).child(header).child(rows.flex(1.0))
        };
        let columns = list_of(order, |stage| *stage, column).horizontal();
        columns
            .reorderable(move |from, to| order.move_item(from, to))
            .fill()
    });
    Stages { app, order, cards }
}

#[test]
fn the_columns_of_a_board_are_put_in_order_as_well() {
    let Stages {
        mut app,
        order,
        cards,
    } = columns_to_order();
    app.drag([60.0, 20.0], [170.0, 30.0], 0.3);
    app.settle();
    assert_eq!(order.get(), [1, 0, 2, 3, 4]);
    let left = |app: &Headless, label: &str| app.find(label).expect(label).frame[0];
    assert_eq!([left(&app, "Stage 1"), left(&app, "Card 1")], [0.0, 130.0]);

    app.drag_held([60.0, 70.0], [180.0, 70.0], 0.3);
    app.settle();
    assert_eq!(cards[0].get(), [10, 0, 1]);
    assert_eq!(cards[1].get(), [11]);
}

#[test]
fn a_card_goes_on_to_columns_that_were_not_there_yet() {
    let Stages { mut app, cards, .. } = columns_to_order();
    app.press([60.0, 70.0]);
    app.advance(0.6);
    app.move_finger([292.0, 75.0], 0.3);
    app.advance(3.0);
    assert!(app.find("Stage 0").is_none(), "its first column is gone");
    app.lift();
    app.settle();
    assert_eq!(cards[4].get(), [0, 40, 41]);
    let all = cards.map(Signal::get).concat();
    assert_eq!(all.len(), 10);
}

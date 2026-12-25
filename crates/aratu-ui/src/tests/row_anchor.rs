use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::Scene;

use super::seeds;
use crate::host::{access, baking, flush, scrolling};
use crate::{
    Anchor, Element, Headless, Insets, Signal, Spring, batch, column, measured_list, mount, row,
    signal, spring, text,
};

const VIEW: f32 = 320.0;
const EXPECTED: f32 = 50.0;

#[derive(Clone)]
struct List {
    items: Signal<Vec<u32>>,
    anchor: Signal<Option<Anchor>>,
    position: Signal<f64>,
    height: Signal<f32>,
    padding: Insets,
    covered: Insets,
    sticks_to_end: bool,
    is_elastic: bool,
    built: Rc<RefCell<Vec<u32>>>,
}

fn at(row: usize, at: f32) -> Anchor {
    Anchor { row, at }
}

fn height_of(item: u32) -> f32 {
    40.0 + (item % 3) as f32 * 16.0
}

impl List {
    fn new(count: u32, anchor: impl Into<Option<Anchor>>) -> Self {
        Self {
            items: signal((0..count).collect()),
            anchor: signal(anchor.into()),
            position: signal(0.0),
            height: signal(VIEW),
            padding: Insets::default(),
            covered: Insets::default(),
            sticks_to_end: false,
            is_elastic: false,
            built: Rc::default(),
        }
    }

    fn open(&self) -> Headless {
        let list = self.clone();
        Headless::new(200.0, 400.0, 1.0, move || {
            column().fill().child(list.element())
        })
    }

    fn element(self) -> Element {
        let (items, height, built) = (self.items, self.height, self.built);
        let item = move |index: usize| items.with(|items| items.get(index).copied().unwrap_or(0));
        let row = move |index: Signal<usize>| {
            let shown = move || item(index.get());
            built.borrow_mut().push(item(index.get_untracked()));
            let label = text(move || format!("item {}", shown()));
            row().height(move || height_of(shown())).child(label)
        };
        let list = measured_list(move || items.with(Vec::len), EXPECTED, row)
            .keys(item)
            .anchored(self.anchor)
            .position(self.position)
            .content_insets(self.covered)
            .padding_edges(self.padding)
            .height(move || height.get())
            .shrink(0.0)
            .overscroll(self.is_elastic);
        if self.sticks_to_end {
            list.stick_to_end()
        } else {
            list
        }
    }
}

fn turn_wheel(app: &Headless, by: f32) {
    scrolling::scroll_at(app.scene(), 100.0, 100.0, 0.0, by);
}

fn top_of(app: &Headless, item: u32) -> Option<f32> {
    let found = app.find(&format!("item {item}"));
    found.map(|found| found.frame[1].round())
}

#[test]
fn a_list_opens_at_the_row_of_its_anchor() {
    for (part, top) in [(0.0, 0.0), (0.5, 124.0), (1.0, 248.0)] {
        let list = List::new(1_000, at(500, part));
        let app = list.open();
        assert_eq!(height_of(500), 72.0);
        assert_eq!(top_of(&app, 500), Some(top), "at {part}");
        let built = list.built.borrow();
        assert!(
            built.iter().all(|item| (485..515).contains(item)),
            "{built:?}"
        );
        assert!(built.len() < 16, "{} rows", built.len());
    }
}

#[test]
fn a_row_near_an_end_of_the_list_goes_as_far_as_the_list_does() {
    for (row, part, top) in [(0, 1.0, 0.0), (1, 0.5, 40.0), (99, 0.0, 280.0)] {
        let list = List::new(100, at(row, part));
        assert_eq!(
            top_of(&list.open(), row as u32),
            Some(top),
            "row {row} at {part}"
        );
    }
    let short = List::new(3, at(2, 0.0));
    assert_eq!(top_of(&short.open(), 0), Some(0.0), "all of it fits");
}

#[test]
fn a_row_stays_in_place_while_those_around_it_are_measured() {
    let list = List::new(1_000, at(500, 0.5));
    let mut app = list.open();
    list.items.update(|items| items[498] += 3_000);
    app.settle();
    assert_eq!(top_of(&app, 500), Some(124.0));
    for height in [200.0, 90.0, 380.0] {
        list.height.set(height);
        app.settle();
        let middle = (height - height_of(500)) / 2.0;
        assert_eq!(top_of(&app, 500), Some(middle), "a view of {height}");
    }
}

#[test]
fn a_row_follows_its_item_until_the_item_leaves() {
    let list = List::new(200, at(100, 0.0));
    let mut app = list.open();
    list.items
        .update(|items| drop(items.splice(40..40, 1_000..1_030)));
    app.settle();
    assert_eq!(top_of(&app, 100), Some(0.0));
    list.items.update(|items| drop(items.drain(20..90)));
    app.settle();
    assert_eq!(top_of(&app, 100), Some(0.0));

    list.items.update(|items| items.retain(|item| *item != 100));
    app.settle();
    assert_eq!(top_of(&app, 100), None);
    let first = top_of(&app, 101).expect("the next one is still there");
    list.height.set(200.0);
    app.settle();
    assert_eq!(top_of(&app, 101), Some(first), "no row is held");
}

#[test]
fn an_anchor_that_comes_with_new_rows_is_one_of_them() {
    let list = List::new(100, at(50, 0.0));
    let mut app = list.open();
    batch(|| {
        list.anchor.set(Some(at(60, 0.0)));
        list.items
            .update(|items| drop(items.splice(0..0, 1_000..1_010)));
    });
    app.settle();
    assert_eq!(top_of(&app, 50), Some(0.0));
    batch(|| {
        list.items.update(|items| drop(items.drain(0..10)));
        list.anchor.set(Some(at(50, 0.0)));
    });
    app.settle();
    assert_eq!(top_of(&app, 50), Some(0.0));
}

#[test]
fn an_anchor_is_of_an_item_and_not_of_a_place() {
    let list = List::new(100, at(50, 0.0));
    let mut app = list.open();
    batch(|| {
        list.anchor.update(|anchor| *anchor = Some(at(50, 0.0)));
        list.items.update(|items| items.swap(50, 70));
    });
    app.settle();
    assert_eq!(top_of(&app, 70), Some(0.0), "it is where the anchor is now");

    turn_wheel(&app, -200.0);
    app.settle();
    let scrolled = top_of(&app, 70).expect("it is still in sight");
    batch(|| {
        list.items
            .update(|items| drop(items.splice(0..0, 1_000..1_010)));
        list.anchor.set(Some(at(60, 0.0)));
    });
    app.settle();
    assert_eq!(top_of(&app, 70), Some(scrolled), "the same item was let go");
}

#[test]
fn a_scroll_lets_go_of_the_row_also_when_more_rows_come_in_the_same_frame() {
    let list = List::new(100, at(50, 0.0));
    let mut app = list.open();
    turn_wheel(&app, 30.0);
    batch(|| {
        list.items
            .update(|items| drop(items.splice(0..0, 1_000..1_010)));
        list.anchor.set(Some(at(60, 0.0)));
    });
    app.settle();
    assert_eq!(top_of(&app, 51), Some(height_of(50) - 30.0));
}

#[test]
fn an_item_is_held_however_many_come_before_it() {
    let list = List::new(100, at(50, 0.0));
    let mut app = list.open();
    batch(|| {
        list.items
            .update(|items| drop(items.splice(0..0, 1_000..6_000)));
        list.anchor.set(Some(at(5_050, 0.0)));
    });
    app.settle();
    assert_eq!(top_of(&app, 50), Some(0.0));
}

#[test]
fn an_item_is_held_in_the_frame_that_changes_what_an_animation_does() {
    let (list, aside) = (List::new(100, at(50, 0.0)), signal(0.0));
    let mark = row().size(9.0, 9.0).shared_element(|| 1, Spring::default());
    let mark = mark.offset(move || [aside.get(), 0.0]);
    let root = column().fill().child(list.clone().element()).child(mark);
    let mut scene = Scene::new();
    mount(&mut scene, root, 200.0, 400.0, 1.0);
    flush::flush(&mut scene, 200.0, 400.0, 1.0);
    spring(aside, 90.0, Spring::default());
    assert!(baking::bake(&mut scene));
    batch(|| {
        list.items
            .update(|items| drop(items.splice(0..0, 1_000..2_000)));
        list.anchor.set(Some(at(1_050, 0.0)));
    });
    flush::flush(&mut scene, 200.0, 400.0, 1.0);
    let elements = access::elements().into_iter();
    let held = elements.filter(|element| element.label == "item 50");
    let tops = held.map(|held| held.frame[1]).collect::<Vec<_>>();
    assert_eq!(tops, [0.0]);
}

#[test]
fn a_list_goes_back_to_a_row_that_is_asked_for_again_after_none() {
    let list = List::new(100, at(50, 0.0));
    let mut app = list.open();
    turn_wheel(&app, 300.0);
    app.settle();
    assert_eq!(top_of(&app, 50), None);
    list.anchor.set(None);
    list.anchor.set(Some(at(50, 0.0)));
    app.settle();
    assert_eq!(top_of(&app, 50), Some(0.0));
}

#[test]
fn an_anchor_waits_for_its_row() {
    let list = List::new(0, at(30, 0.0));
    let mut app = list.open();
    list.items.set((0..20).collect());
    app.settle();
    assert_eq!(top_of(&app, 0), Some(0.0));
    list.items.set((0..200).collect());
    app.settle();
    assert_eq!(top_of(&app, 30), Some(0.0));
}

#[test]
fn a_finger_a_wheel_and_the_position_let_go_of_the_row() {
    let scrolls: [fn(&mut Headless, &List); 3] = [
        |app, _| app.drag([100.0, 200.0], [100.0, 150.0], 0.5),
        |app, _| turn_wheel(app, 50.0),
        |_, list| list.position.update(|to| *to += 50.0),
    ];
    for (way, scroll) in scrolls.into_iter().enumerate() {
        let list = List::new(1_000, at(500, 0.0));
        let mut app = list.open();
        scroll(&mut app, &list);
        app.settle();
        let top = top_of(&app, 501).expect("the next row is in sight");
        assert!(top < 72.0, "way {way}: {top}");
        list.height.set(200.0);
        app.settle();
        assert_eq!(top_of(&app, 501), Some(top), "way {way}: no row is held");

        list.anchor.set(Some(at(500, 0.0)));
        app.settle();
        assert_eq!(
            top_of(&app, 501),
            Some(top),
            "way {way}: it is not another one"
        );
        list.anchor.set(Some(at(700, 0.0)));
        app.settle();
        assert_eq!(top_of(&app, 700), Some(0.0), "way {way}");
    }
}

#[test]
fn a_row_is_placed_inside_of_the_padding_and_of_what_covers_the_view() {
    let mut list = List::new(1_000, at(0, 0.0));
    list.padding = Insets {
        top: 10.0,
        bottom: 20.0,
        ..Insets::default()
    };
    list.covered = Insets {
        top: 50.0,
        bottom: 30.0,
        ..Insets::default()
    };
    let mut app = list.open();
    assert_eq!(top_of(&app, 0), Some(60.0));
    list.anchor.set(Some(at(400, 0.0)));
    app.settle();
    assert_eq!(top_of(&app, 400), Some(60.0));
    list.anchor.set(Some(at(400, 1.0)));
    app.settle();
    assert_eq!(top_of(&app, 400), Some(VIEW - 50.0 - height_of(400)));
    list.anchor.set(Some(at(999, 1.0)));
    app.settle();
    assert_eq!(top_of(&app, 999), Some(VIEW - 50.0 - height_of(999)));
}

#[test]
fn a_list_that_sticks_to_its_end_does_so_once_its_row_is_let_go() {
    let mut list = List::new(100, at(50, 0.0));
    list.sticks_to_end = true;
    let mut app = list.open();
    assert_eq!(top_of(&app, 50), Some(0.0));
    list.items.update(|items| items.push(100));
    app.settle();
    assert_eq!(top_of(&app, 50), Some(0.0));

    list.anchor.set(None);
    list.items.update(|items| items.push(101));
    app.settle();
    assert_eq!(top_of(&app, 50), Some(0.0), "it is not at its end");
    turn_wheel(&app, 9_000.0);
    app.settle();
    list.items.update(|items| items.push(102));
    app.settle();
    assert_eq!(top_of(&app, 102), Some(VIEW - height_of(102)));
}

#[test]
fn a_list_let_go_at_its_end_goes_on_sticking_to_it() {
    let mut list = List::new(100, at(99, 1.0));
    list.sticks_to_end = true;
    let mut app = list.open();
    list.anchor.set(None);
    app.settle();
    list.items.update(|items| items.push(100));
    app.settle();
    assert_eq!(top_of(&app, 100), Some(VIEW - height_of(100)));
}

#[test]
fn a_finger_that_only_pulls_the_content_lets_go_of_the_row_too() {
    let mut list = List::new(100, at(0, 0.0));
    list.is_elastic = true;
    let mut app = list.open();
    list.items.update(|items| items.insert(0, 1_000));
    app.settle();
    assert_eq!(top_of(&app, 0), Some(0.0), "it is held");
    list.anchor.update(|_| ());
    app.settle();
    assert_eq!(top_of(&app, 1_000), Some(0.0), "another item is");

    app.drag([100.0, 100.0], [100.0, 160.0], 0.3);
    app.settle();
    list.items.update(|items| items.insert(0, 1_001));
    app.settle();
    assert_eq!(top_of(&app, 1_001), Some(0.0), "it is at the start again");
}

struct Random(u32);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % limit
    }
}

fn tops_in_sight(app: &Headless, height: f32) -> Vec<(String, f32)> {
    let elements = app.elements().into_iter();
    let shown = elements.map(|element| (element.label.clone(), element.frame));
    let shown = shown.filter(|(_, [_, y, _, h])| *y < height && y + h > 0.0);
    shown
        .map(|(label, [_, y, ..])| (label, y.round()))
        .collect()
}

#[test]
fn a_held_row_is_where_a_new_list_shows_it() {
    for seed in seeds(40) {
        let mut random = Random(seed);
        let list = List::new(60, None);
        let mut app = list.open();
        let (mut held, mut next, mut story) = (None, 60, Vec::new());
        for _ in 0..12 {
            let mut items = list.items.get_untracked();
            match random.below(6) {
                0 | 1 if !items.is_empty() => {
                    let item = items[random.below(items.len())];
                    held = Some((item, [0.0, 0.5, 1.0][random.below(3)]));
                }
                2 => {
                    let at = random.below(items.len() + 1);
                    let many = [1, 4, 30][random.below(3)];
                    drop(items.splice(at..at, next..next + many));
                    next += many;
                }
                3 if !items.is_empty() => {
                    let first = random.below(items.len());
                    let last = (first + random.below(9)).min(items.len());
                    drop(items.drain(first..last));
                }
                4 => list
                    .height
                    .set([90.0, 200.0, 320.0, 380.0][random.below(4)]),
                _ => turn_wheel(&app, 0.0),
            }
            let row = held.and_then(|(item, at)| {
                let row = items.iter().position(|other| *other == item)?;
                Some(Anchor { row, at })
            });
            batch(|| {
                list.items.set(items.clone());
                list.anchor.set(row);
            });
            app.settle();
            if row.is_some() {
                let height = list.height.get_untracked();
                story.push((items, row, height, tops_in_sight(&app, height)));
            }
        }
        for (items, anchor, height, shown) in story {
            let mut new = List::new(0, anchor);
            new.items = signal(items);
            new.height = signal(height);
            let shown_anew = tops_in_sight(&new.open(), height);
            assert_eq!(shown, shown_anew, "seed {seed}, {anchor:?} in {height}");
        }
    }
}

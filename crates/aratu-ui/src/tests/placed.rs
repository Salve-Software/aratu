use super::{BLUE, GREEN, RED};
use crate::host::testing;
use crate::{
    Element, Headless, Insets, Signal, Stack, column, element_ref, horizontal_scroll, list, row,
    scroll, show, signal, stack, tabs, text,
};

const FRAME: f64 = 1.0 / 120.0;
const TABS: usize = 6;

fn count(what: fn() -> usize, work: impl FnOnce()) -> usize {
    let before = what();
    work();
    what() - before
}

// Each has a part that may move, and so a layer of its own.
fn rows(name: usize) -> Element {
    let rows = (0..14).map(move |at| {
        let is_on = signal(at % 2 == 0);
        let knob = row().size(10.0, 10.0).background(BLUE);
        let knob = knob.offset(move || [if is_on.get() { 10.0 } else { 0.0 }, 0.0]);
        let row = row().height(30.0).shrink(0.0).background(GREEN);
        row.child(text(format!("Row {at} of {name}"))).child(knob)
    });
    scroll().fill().children(rows)
}

struct App {
    app: Headless,
    screens: Stack<usize>,
    selected: Signal<usize>,
    count: Signal<u32>,
}

fn with_tabs(opened: usize) -> App {
    let (screens, selected, count) = (Stack::new(0), signal(0), signal(10));
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        stack(screens, move |screen| {
            if screen != 0 {
                return column().fill().background(RED).child(text("Details"));
            }
            let bar = text(move || count.get().to_string());
            let pages = row().flex(1.0).child(tabs(selected, TABS, rows));
            column().fill().child(bar.height(20.0)).child(pages)
        })
    });
    for tab in (0..opened).rev() {
        selected.set(tab);
        app.settle();
    }
    App {
        app,
        screens,
        selected,
        count,
    }
}

#[test]
fn only_the_element_that_moves_is_placed() {
    let by = signal(0.0);
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        let mover = row().size(10.0, 10.0).background(RED);
        let mover = mover.offset(move || [by.get(), 0.0]);
        column().fill().child(mover).child(rows(0))
    });
    let placed = count(testing::placed_panes, || {
        by.set(5.0);
        app.settle();
    });
    assert_eq!(placed, 1);
}

// The `show` that each is in goes along.
#[test]
fn a_screen_that_moves_leaves_the_tabs_that_are_hidden() {
    let placed = [1, TABS].map(|opened| {
        let App {
            mut app, screens, ..
        } = with_tabs(opened);
        screens.push(1);
        app.advance(FRAME);
        count(testing::placed_panes, || app.advance(FRAME))
    });
    assert_eq!(placed[1] - placed[0], TABS - 1);
}

#[test]
fn the_way_of_a_screen_is_played_with_every_tab_opened() {
    let App {
        mut app, screens, ..
    } = with_tabs(TABS);
    screens.push(1);
    app.advance(FRAME);
    assert!(!app.needs_frames());
}

#[test]
fn a_tab_that_opens_does_not_go_through_the_layers_over_it() {
    let [one, four] = [&[5][..], &[5, 4, 3, 2]].map(|over_it| {
        let App {
            mut app, selected, ..
        } = with_tabs(1);
        for tab in over_it {
            selected.set(*tab);
            app.settle();
        }
        count(testing::layers_asked_for_their_pane, || {
            selected.set(1);
            app.settle();
        })
    });
    assert!(
        four < one + one / 2,
        "{one} and {four}, though 4 times as many"
    );
}

#[test]
fn a_hidden_tab_is_in_its_place_once_it_shows() {
    let App {
        mut app,
        screens,
        selected,
        ..
    } = with_tabs(TABS);
    screens.push(1);
    app.advance(3.0 * FRAME);
    app.set_size(240.0, 380.0);
    app.set_safe_area(Insets::all(10.0));
    app.settle();
    screens.pop();
    app.advance(3.0 * FRAME);
    selected.set(4);
    app.settle();

    let mut anew = with_tabs(TABS);
    anew.app.set_size(240.0, 380.0);
    anew.app.set_safe_area(Insets::all(10.0));
    anew.selected.set(4);
    anew.app.settle();
    let shown = |app: &Headless| {
        let all = app.elements().into_iter();
        all.map(|one| (one.label, one.frame)).collect::<Vec<_>>()
    };
    assert_eq!(shown(&app), shown(&anew.app));
    let drawn = |app: &Headless| {
        let points = (0..12).map(|at| app.scene().hit_test(15.0, 45.0 + 30.0 * at as f32));
        points.map(|hit| hit.is_some()).collect::<Vec<_>>()
    };
    assert_eq!(drawn(&app), drawn(&anew.app));
}

#[test]
fn a_handle_knows_where_a_hidden_element_went() {
    let (by, handle) = (signal(0.0), element_ref());
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        let inside = row().size(20.0, 20.0).background(RED).reference(handle);
        let inside = inside.offset(|| [5.0, 0.0]);
        let hidden = column().opacity(|| 0.0).child(inside);
        column().offset(move || [by.get(), 0.0]).child(hidden)
    });
    let left = || handle.frame().map(|frame| frame.x);
    assert_eq!(left(), Some(5.0));
    by.set(40.0);
    let placed = count(testing::placed_panes, || app.settle());
    assert_eq!(placed, 1, "what is hidden stays");
    assert_eq!(left(), Some(45.0));
}

#[test]
fn an_element_that_is_shown_before_its_place_is_asked_for_shows_with_all_in_it() {
    let (is_shown, handle) = (signal(false), element_ref());
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        let mark = row().size(20.0, 20.0).background(RED).reference(handle);
        let mark = mark.offset(|| [5.0, 0.0]);
        let opacity = move || if is_shown.get() { 1.0 } else { 0.0 };
        column().fill().child(column().opacity(opacity).child(mark))
    });
    assert!(app.scene().hit_test(10.0, 5.0).is_none());
    is_shown.set(true);
    assert_eq!(handle.frame().map(|frame| frame.x), Some(5.0));
    app.settle();
    assert!(app.scene().hit_test(10.0, 5.0).is_some());
}

#[test]
fn an_element_that_was_shown_only_between_two_frames_stays_hidden() {
    let (is_shown, by, handle) = (signal(false), signal(0.0), element_ref());
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        let mark = row().size(20.0, 20.0).background(RED).reference(handle);
        let mark = mark.offset(move || [by.get(), 0.0]);
        let between = column().offset(|| [1.0, 0.0]).child(mark);
        let opacity = move || if is_shown.get() { 1.0 } else { 0.0 };
        column()
            .fill()
            .child(column().opacity(opacity).child(between))
    });
    is_shown.set(true);
    assert!(handle.frame().is_some());
    is_shown.set(false);
    by.set(5.0);
    app.settle();
    assert!(app.scene().hit_test(10.0, 5.0).is_none());
}

fn shelf(number: impl Fn() -> usize + Copy + 'static) -> Element {
    let names = (0..3).map(|at| text(move || format!("{at} of {}", number())));
    let shelf = horizontal_scroll().height(100.0).shrink(0.0);
    shelf.gap(20.0).children(names)
}

fn list_of_shelves(position: Signal<f64>) -> Element {
    let shelves = list(60, 100.0, |index| shelf(move || index.get()));
    shelves.fill().position(position)
}

fn page_of_shelves(position: Signal<f64>) -> Element {
    let shelves = (0..60).map(|index| shelf(move || index));
    scroll().fill().position(position).children(shelves)
}

fn moved_page_of_shelves(position: Signal<f64>) -> Element {
    let shelves = (0..20).map(|index| shelf(move || index));
    let moved = column().children(shelves);
    moved.offset(move || [0.0, -position.get() as f32])
}

#[test]
fn what_scrolls_in_another_is_drawn_as_it_comes_into_sight() {
    let places = || (1..=40).map(|step| f64::from(step) * 23.0);
    for build in [list_of_shelves, page_of_shelves, moved_page_of_shelves] {
        let open = move |position| Headless::new(200.0, 400.0, 1.0, move || build(position));
        let position = signal(0.0);
        let mut app = open(position);
        let scrolled = places().map(|place| {
            position.set(place);
            app.settle();
            app.picture().pixels().to_vec()
        });
        let scrolled: Vec<_> = scrolled.collect();
        for (place, seen) in places().zip(scrolled) {
            let anew = open(signal(place)).picture();
            assert!(anew.pixels() == seen, "at {place}");
        }
    }
}

#[test]
fn a_text_that_changes_arranges_no_layers() {
    let App {
        mut app,
        count: number,
        ..
    } = with_tabs(TABS);
    let arranged = count(testing::arranged_layers, || {
        number.set(11);
        app.settle();
    });
    assert_eq!(arranged, 0);
}

#[test]
fn a_float_that_grows_goes_over_the_ones_it_covers() {
    let is_large = signal(false);
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        let square = |color| row().absolute().size(20.0, 20.0).background(color);
        let below = square(RED).left(60.0);
        let grows = column().absolute().background(BLUE);
        let grows = grows.child(show(is_large, || row().size(100.0, 10.0)));
        let grows = grows.child(row().size(20.0, 10.0));
        column().fill().child(below.opacity(|| 1.0)).child(grows)
    });
    let color = |app: &Headless| super::quad_at(app.scene(), 70.0, 5.0).1.fill;
    assert_eq!(color(&app), RED);
    is_large.set(true);
    app.settle();
    assert_eq!(color(&app), BLUE);
}

#[test]
fn only_what_tells_how_far_it_went_is_followed() {
    let position = signal(0.0);
    let app = Headless::new(200.0, 400.0, 1.0, move || {
        let shelves = (0..10).map(|_| horizontal_scroll().height(20.0).child(row().width(400.0)));
        scroll().fill().position(position).children(shelves)
    });
    assert_eq!(testing::followed_scrollers(), 1);
    drop(app);
}

fn photos_that_fly(name: usize) -> Element {
    let photos = (0..14).map(move |at| {
        let photo = row().size(10.0, 10.0).background(BLUE);
        let photo = photo.shared_element(move || (name, at), crate::Spring::default());
        let row = row().height(30.0).shrink(0.0).background(GREEN);
        row.child(text(format!("Row {at} of {name}"))).child(photo)
    });
    scroll().fill().children(photos)
}

#[test]
fn the_way_of_a_screen_is_played_with_photos_in_every_tab() {
    let (screens, selected) = (Stack::new(0), signal(0));
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        stack(screens, move |screen| {
            if screen != 0 {
                return column().fill().background(RED).child(text("Details"));
            }
            column()
                .fill()
                .child(row().flex(1.0).child(tabs(selected, TABS, photos_that_fly)))
        })
    });
    for tab in (0..TABS).rev() {
        selected.set(tab);
        app.settle();
    }
    screens.push(1);
    app.advance(FRAME);
    assert!(!app.needs_frames());
}

#[test]
fn a_shared_element_in_a_hidden_tab_is_in_its_place_once_a_screen_is_played() {
    let (screens, selected, handle) = (Stack::new(0), signal(0), element_ref());
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        stack(screens, move |screen| {
            if screen != 0 {
                return column().fill().background(RED).child(text("Details"));
            }
            let page = move |name: usize| {
                let photo = row().size(10.0, 10.0).background(BLUE);
                let photo = photo.shared_element(move || name, crate::Spring::default());
                let photo = if name == 1 {
                    photo.reference(handle)
                } else {
                    photo
                };
                column()
                    .fill()
                    .child(row().height(30.0).shrink(0.0))
                    .child(photo)
            };
            column()
                .fill()
                .child(row().flex(1.0).child(tabs(selected, 2, page)))
        })
    });
    selected.set(1);
    app.settle();
    selected.set(0);
    app.settle();
    let node = handle.node().expect("it is mounted");
    screens.push(1);
    app.advance(FRAME);
    assert!(!app.needs_frames());
    app.settle();
    let painted_before_it_is_asked = testing::painted_frame(node);
    assert_eq!(Some(painted_before_it_is_asked), handle.frame());
}

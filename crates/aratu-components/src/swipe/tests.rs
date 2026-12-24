use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{
    Element, Headless, Signal, column, horizontal_scroll, list, row, scroll, signal, text,
};

use crate::{Swipeable, list_row, separator, swipe_action, swipeable, theme};

const WIDTH: f32 = 400.0;

#[derive(Clone, Default)]
struct Done(Rc<RefCell<Vec<&'static str>>>);

impl Done {
    fn tell(&self, what: &'static str) -> impl Fn() + 'static {
        let done = Rc::clone(&self.0);
        move || done.borrow_mut().push(what)
    }

    fn take(&self) -> Vec<&'static str> {
        self.0.take()
    }
}

fn mail(done: &Done, name: &'static str) -> Swipeable {
    let content = list_row(name).on_tap(done.tell("open"));
    swipeable(content)
        .leading(swipe_action("Read", done.tell("read")))
        .trailing(swipe_action("Delete", done.tell("delete")).destructive())
        .trailing(swipe_action("Archive", done.tell("archive")))
}

fn inbox() -> (Done, Headless) {
    let done = Done::default();
    let rows = [mail(&done, "Tide"), mail(&done, "Boat")];
    let app = Headless::new(WIDTH, 800.0, 1.0, move || {
        let page = scroll().fill().children(rows.map(Element::from));
        page.children((0..40).map(|_| row().height(60.0).shrink(0.0)))
    });
    (done, app)
}

fn swipe(app: &mut Headless, by: f32, seconds: f32) {
    app.drag([200.0, 26.0], [200.0 + by, 26.0], seconds);
    app.settle();
}

fn end_of(app: &Headless, label: &str) -> f32 {
    let [x, _, width, _] = app.find(label).expect("it is there").frame;
    x + width
}

#[test]
fn a_swipe_shows_the_actions_and_a_tap_does_one() {
    let (done, mut app) = inbox();
    assert_eq!(app.read(), ["Tide", "Boat"]);
    swipe(&mut app, -130.0, 1.0);
    assert_eq!(app.read(), ["Tide", "Archive", "Delete", "Boat"]);
    assert_eq!(end_of(&app, "Tide"), WIDTH - 160.0);
    let actions = ["Archive", "Delete"].map(|name| app.find(name).expect(name).frame[0]);
    assert_eq!(actions, [WIDTH - 160.0, WIDTH - 80.0]);
    app.tap_at(WIDTH - 120.0, 26.0);
    assert_eq!(done.take(), ["archive"]);
    app.settle();
    assert_eq!(app.read(), ["Tide", "Boat"]);

    swipe(&mut app, 70.0, 1.0);
    assert_eq!(end_of(&app, "Read"), 80.0);
    app.tap_at(40.0, 26.0);
    assert_eq!(done.take(), ["read"]);
}

#[test]
fn a_short_swipe_goes_back_and_a_quick_one_opens() {
    let (done, mut app) = inbox();
    swipe(&mut app, -60.0, 1.0);
    assert_eq!(app.read(), ["Tide", "Boat"]);
    swipe(&mut app, -60.0, 0.05);
    assert_eq!(end_of(&app, "Tide"), WIDTH - 160.0);
    swipe(&mut app, 60.0, 0.05);
    assert_eq!(end_of(&app, "Tide"), WIDTH);
    assert!(done.take().is_empty());
}

#[test]
fn a_long_swipe_does_the_action_at_the_edge() {
    let (done, mut app) = inbox();
    app.drag([100.0, 26.0], [380.0, 26.0], 0.5);
    assert_eq!(done.take(), ["read"]);
    app.settle();
    assert_eq!(app.read(), ["Tide", "Boat"]);

    app.drag([380.0, 26.0], [100.0, 26.0], 0.5);
    assert_eq!(done.take(), ["delete"]);
    app.advance(0.4);
    let left = app.find("Tide").map_or(0.0, |tide| tide.frame[2]);
    assert!(left < 10.0, "it slides out: {left}");
    app.advance(1.0);
    app.settle();
    assert_eq!(end_of(&app, "Tide"), WIDTH, "nobody took it away");
}

#[test]
fn an_open_row_that_is_dragged_back_shows_no_other_side() {
    let (done, mut app) = inbox();
    swipe(&mut app, -130.0, 1.0);
    app.drag([20.0, 26.0], [390.0, 26.0], 0.5);
    app.settle();
    assert_eq!(app.read(), ["Tide", "Boat"], "it closes, and no more");
    assert!(done.take().is_empty());
}

#[test]
fn a_press_anywhere_else_closes_the_row() {
    let (done, mut app) = inbox();
    swipe(&mut app, -130.0, 1.0);
    app.tap_at(100.0, 26.0);
    assert!(done.take().is_empty(), "its own content is covered");
    app.settle();
    assert_eq!(app.read(), ["Tide", "Boat"]);

    swipe(&mut app, -130.0, 1.0);
    app.tap("Boat");
    assert_eq!(done.take(), ["open"]);
    app.settle();
    assert_eq!(app.read(), ["Tide", "Boat"]);

    swipe(&mut app, -130.0, 1.0);
    app.drag([200.0, 78.0], [330.0, 78.0], 1.0);
    app.settle();
    assert_eq!(app.read(), ["Tide", "Boat", "Read"]);
}

#[test]
fn scrolling_closes_the_row() {
    let (_, mut app) = inbox();
    for x in [100.0, WIDTH - 40.0] {
        swipe(&mut app, -130.0, 1.0);
        app.drag([x, 40.0], [x, 25.0], 0.5);
        app.settle();
        assert_eq!(app.read(), ["Tide", "Boat"], "from {x}");
        app.drag([x, 25.0], [x, 200.0], 0.5);
        app.settle();
    }
}

#[test]
fn a_row_can_leave_its_actions_to_taps() {
    let done = Done::default();
    let content = mail(&done, "Tide").only_taps();
    let mut app = Headless::new(WIDTH, 800.0, 1.0, || column().fill().child(content));
    app.drag([390.0, 26.0], [20.0, 26.0], 0.5);
    app.settle();
    assert_eq!(end_of(&app, "Tide"), WIDTH - 160.0);
    assert!(done.take().is_empty());
}

#[test]
fn a_swipe_to_a_side_with_no_actions_is_for_what_is_around() {
    let position = signal(400.0);
    let mut app = Headless::new(WIDTH, 800.0, 1.0, move || {
        let delete = swipe_action("Delete", || {});
        let mail = swipeable(list_row("Tide")).trailing(delete);
        let page = |content: Element| column().width(WIDTH).shrink(0.0).child(content);
        horizontal_scroll()
            .fill()
            .paged()
            .position(position)
            .child(page(row()))
            .child(page(mail.into()))
    });
    swipe(&mut app, -70.0, 1.0);
    assert_eq!((position.get(), app.read().len()), (400.0, 2));
    swipe(&mut app, 70.0, 1.0);
    assert_eq!((position.get(), app.read().len()), (400.0, 1));
    app.drag([100.0, 26.0], [350.0, 26.0], 0.3);
    app.settle();
    assert_eq!(position.get(), 0.0);
}

#[test]
fn a_row_used_for_another_item_is_closed() {
    let names = signal(vec!["Tide", "Boat"]);
    let mut app = Headless::new(WIDTH, 800.0, 1.0, move || {
        let row_at = move |index: Signal<usize>| {
            let name = move || names.with(|names| names.get(index.get()).copied());
            let delete = move || {
                names.update(|names| {
                    names.remove(index.get_untracked());
                });
            };
            let content = list_row(move || name().unwrap_or_default().to_owned());
            let content = content.on_tap(|| {});
            let delete = swipe_action("Delete", delete).destructive();
            swipeable(content).trailing(delete).item(name).into()
        };
        list(move || names.with(Vec::len), 60.0, row_at).fill()
    });
    app.drag([380.0, 26.0], [100.0, 26.0], 0.5);
    assert_eq!(app.read(), ["Boat"]);
    assert_eq!(end_of(&app, "Boat"), WIDTH);
}

#[test]
fn screen_readers_do_the_actions_without_a_swipe() {
    let (done, mut app) = inbox();
    let row = app.find("Tide").expect("the row");
    assert_eq!(row.actions, ["Read", "Delete", "Archive"]);
    app.act("Tide", "Archive");
    assert_eq!(done.take(), ["archive"]);
}

#[test]
fn a_row_fills_the_place_it_is_given() {
    let app = Headless::new(WIDTH, 800.0, 1.0, || {
        let row_at = |_: Signal<usize>| {
            let content = row().child(text("Tide")).background(theme::surface);
            swipeable(content.on_tap(|| {}))
                .trailing(swipe_action("Delete", || {}))
                .into()
        };
        let rows = list(1, 90.0, row_at).height(200.0);
        column().fill().child(rows).child(separator())
    });
    assert_eq!(app.find("Tide").expect("the row").frame[3], 90.0);
}

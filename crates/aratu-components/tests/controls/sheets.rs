use aratu_ui::{Headless, Signal, column, safe_area, signal};

use crate::Done;
use crate::ink::{bounds, frame, middle, pixel_at};
use crate::phone::{USUAL, open};
use aratu_components::{Sheet, body, button, sheet, text_field};

fn options(is_open: Signal<bool>) -> Sheet {
    sheet(is_open, || column().height(400.0).child(body("Options")))
}

fn with_sheet(is_open: Signal<bool>, change: impl FnOnce(Sheet) -> Sheet + 'static) -> Headless {
    let mut app = open(USUAL, move || column().child(change(options(is_open))));
    app.settle();
    app
}

#[test]
fn a_sheet_that_is_caught_on_its_way_out_can_be_closed() {
    let is_open = signal(true);
    let mut app = with_sheet(is_open, |sheet| sheet);
    app.tap_at(200.0, 100.0);
    app.advance(0.1);
    let [x, y] = middle(frame(&app, "Options"));
    app.press([x, y + 20.0]);
    app.move_finger([x, y - 150.0], 0.15);
    app.lift();
    app.settle();
    app.tap_at(200.0, 100.0);
    app.settle();
    let shown = app.find("Options").map(|options| options.frame);
    assert_eq!(shown, None, "`is_open` is {}", is_open.get());
}

#[test]
fn a_sheet_that_the_app_closes_leaves_also_under_a_finger() {
    let is_open = signal(true);
    let mut app = with_sheet(is_open, Sheet::not_dismissible);
    let [x, y] = middle(frame(&app, "Options"));
    app.press([x, y]);
    app.move_finger([x, y + 40.0], 0.2);
    is_open.set(false);
    app.advance(0.05);
    app.move_finger([x, y + 41.0], 0.05);
    app.lift();
    app.settle();
    let shown = app.find("Options").map(|options| options.frame);
    assert_eq!(shown, None, "`is_open` is {}", is_open.get());
}

#[test]
fn the_keyboard_leaves_with_the_sheet() {
    let is_open = signal(true);
    let mut app = open(USUAL, move || {
        let field = || text_field(signal(String::new())).label("Name");
        column().child(sheet(is_open, move || column().child(field())))
    });
    app.settle();
    app.tap("Name");
    app.settle();
    is_open.set(false);
    app.advance(0.05);
    assert!(!app.is_keyboard_shown(), "it is shown after 0.05 s");
}

#[test]
fn a_double_tap_on_what_opens_a_sheet_leaves_it_open() {
    let is_open = signal(false);
    let mut app = open(USUAL, move || {
        let filter = button("Filter").on_tap(move || is_open.set(true));
        column()
            .padding_edges(safe_area)
            .child(filter)
            .child(options(is_open))
    });
    let [x, y] = middle(frame(&app, "Filter"));
    app.tap_at(x, y);
    app.advance(0.1);
    app.tap_at(x, y);
    app.settle();
    assert!(is_open.get());
}

#[test]
fn a_tap_reaches_the_app_once_the_sheet_is_out_of_sight() {
    let (is_open, done) = (signal(true), Done::new());
    let mut app = open(USUAL, move || {
        let page = column().flex(1.0).on_tap(done.tell("page"));
        column().child(page).child(options(is_open))
    });
    app.settle();
    is_open.set(false);
    app.advance(0.4);
    let rest = bounds(&mut app, [0.0, 0.0, 390.0, 800.0], |pixel| pixel[0] < 243);
    assert_eq!(rest, None, "only its shadow is on the screen");
    app.tap_at(200.0, 100.0);
    assert_eq!(done.get(), ["page"]);
}

#[test]
fn the_shadow_of_a_sheet_does_not_go_in_one_frame() {
    let is_open = signal(true);
    let mut app = with_sheet(is_open, |sheet| sheet);
    is_open.set(false);
    app.advance(0.42);
    let mut before = pixel_at(&mut app, [195.0, 842.0])[0];
    for frame in 50..80 {
        app.advance(1.0 / 120.0);
        let now = pixel_at(&mut app, [195.0, 842.0])[0];
        assert!(
            now.abs_diff(before) <= 5,
            "from {before} to {now} in frame {frame}"
        );
        before = now;
    }
}

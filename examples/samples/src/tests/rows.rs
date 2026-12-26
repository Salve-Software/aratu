//! A list used as with a finger: held and dragged, swiped, closed and opened again.

use aratu::{Appearance, Headless};

use super::run;

fn open() -> Headless {
    let mut app = Headless::launch(run);
    app.tap("Rows");
    app.settle();
    app
}

fn close_and_open_again(app: &mut Headless) {
    app.relaunch(run);
    app.tap("Rows");
    app.settle();
}

fn center_of(app: &Headless, label: &str) -> [f32; 2] {
    let [x, y, width, height] = app.find(label).expect(label).frame;
    [x + width / 2.0, y + height / 2.0]
}

fn is_below(app: &Headless, label: &str, other: &str) -> bool {
    center_of(app, label)[1] > center_of(app, other)[1]
}

#[test]
fn a_row_that_is_held_and_dragged_stays_where_it_was_put() {
    let mut app = open();
    let (from, to) = (center_of(&app, "Albatross"), center_of(&app, "Curlew"));
    app.drag_held(from, to, 0.4);
    app.settle();
    assert!(is_below(&app, "Albatross", "Curlew"));
    close_and_open_again(&mut app);
    assert!(is_below(&app, "Albatross", "Curlew"));
}

#[test]
fn the_handle_takes_a_row_at_once() {
    let mut app = open();
    let (from, to) = (center_of(&app, "Egret"), center_of(&app, "Albatross"));
    app.drag([355.0, from[1]], [355.0, to[1] - 10.0], 0.4);
    app.settle();
    assert!(is_below(&app, "Albatross", "Egret"));
}

#[test]
fn a_row_is_deleted_by_a_long_swipe_or_by_a_short_one_and_a_tap() {
    let mut app = open();
    let [_, y] = center_of(&app, "Curlew");
    app.drag([300.0, y], [10.0, y], 0.3);
    app.settle();
    assert!(app.find("Curlew").is_none());
    let [_, y] = center_of(&app, "Barnacle");
    app.drag([300.0, y], [210.0, y], 0.3);
    app.settle();
    app.tap("Delete");
    app.settle();
    close_and_open_again(&mut app);
    assert!(app.find("Barnacle").is_none() && app.find("Curlew").is_none());
}

#[test]
fn pictures() {
    for (appearance, look) in [(Appearance::Light, "light"), (Appearance::Dark, "dark")] {
        let mut app = open();
        app.set_appearance(appearance);
        let save = |app: &mut Headless, state: &str| {
            let file = format!("target/pictures/rows{state}-{look}.png");
            app.save_picture(file).expect("a picture");
        };
        save(&mut app, "");
        let [x, y] = center_of(&app, "Barnacle");
        app.press([x, y]);
        app.advance(0.6);
        app.move_finger([x, y + 90.0], 0.3);
        save(&mut app, "-dragged");
        app.lift();
        app.settle();
        let [_, y] = center_of(&app, "Dipper");
        app.drag([300.0, y], [210.0, y], 0.3);
        app.settle();
        save(&mut app, "-swiped");
    }
}

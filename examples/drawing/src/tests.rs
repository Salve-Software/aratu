use aratu::{Headless, images};

use super::*;

fn open() -> Headless {
    Headless::new(400.0, 900.0, 2.0, || screen(Script::None))
}

fn value(app: &Headless, label: &str) -> String {
    app.find(label).expect("the drawing").value
}

fn ends_of_the_lines(app: &Headless) -> [f32; 2] {
    let chart = app.find("Chart of the tide").expect("the chart");
    let [x, _, width, _] = chart.frame;
    let mut beside = 0.0;
    images::draw([1.0; 2], 2.0, |canvas| {
        beside = canvas.measure_text("3 m", 12.0)[0];
    });
    [x + beside + 8.0, x + width]
}

#[test]
fn the_chart_tells_the_tide_at_the_hour_under_the_finger() {
    let mut app = open();
    assert!(value(&app, "Chart of the tide").ends_with("at 09:30"));
    let [_, y, _, height] = app
        .find("Chart of the tide")
        .map(|chart| chart.frame)
        .expect("the chart");
    let [left, right] = ends_of_the_lines(&app);
    let at = |part: f32| [left + (right - left) * part, y + height / 2.0];
    app.tap_at(at(0.5)[0], at(0.5)[1]);
    assert!(value(&app, "Chart of the tide").ends_with("at 12:00"));
    app.drag(at(0.5), at(0.75), 0.4);
    assert!(value(&app, "Chart of the tide").ends_with("at 18:00"));
    app.drag(at(0.5), at(1.1), 0.4);
    assert!(
        value(&app, "Chart of the tide").ends_with("at 24:00"),
        "no later"
    );
}

#[test]
fn the_chart_grows_with_the_letters_of_its_axes() {
    let mut app = open();
    let height = |app: &Headless| app.find("Chart of the tide").expect("the chart").frame[3];
    assert_eq!(height(&app), 180.0);
    app.set_text_scale(2.0);
    assert_eq!(height(&app), 210.0);
}

#[test]
fn each_drag_on_the_pad_is_a_line_until_it_is_cleared() {
    let mut app = open();
    let [x, y, ..] = app.find("Signature").map(|pad| pad.frame).expect("the pad");
    for step in 0..3 {
        let from = [x + 40.0 + 60.0 * step as f32, y + 20.0];
        app.drag(from, [from[0] + 30.0, from[1] + 80.0], 0.2);
    }
    assert_eq!(value(&app, "Signature"), "3 lines");
    app.tap("Clear");
    assert_eq!(value(&app, "Signature"), "0 lines");
}

#[test]
fn the_script_writes_one_line_and_begins_again() {
    let mut app = Headless::new(400.0, 900.0, 2.0, || screen(Script::Write));
    let mut last = app.picture();
    for _ in 0..8 {
        app.advance(0.5);
        assert_eq!(value(&app, "Signature"), "1 lines");
        let picture = app.picture();
        assert_ne!(picture, last);
        last = picture;
    }
}

#[test]
fn nothing_is_wrong_on_any_phone() {
    aratu::explorer::explore(|| run(Arguments::from_script(None)));
}

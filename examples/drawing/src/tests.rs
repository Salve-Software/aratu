use aratu::Headless;

use super::*;

fn open() -> Headless {
    Headless::new(400.0, 900.0, 2.0, || screen(Script::None))
}

fn value(app: &Headless, label: &str) -> String {
    app.find(label).expect("the drawing").value
}

#[test]
fn the_chart_tells_the_tide_at_the_hour_under_the_finger() {
    let mut app = open();
    assert!(value(&app, "Chart of the tide").ends_with("at 09:30"));
    let [x, y, width, height] = app
        .find("Chart of the tide")
        .map(|chart| chart.frame)
        .expect("the chart");
    let middle = y + height / 2.0;
    app.tap_at(x + width / 2.0, middle);
    assert!(value(&app, "Chart of the tide").ends_with("at 12:00"));
    app.drag([x + width / 2.0, middle], [x + width * 0.75, middle], 0.4);
    assert!(value(&app, "Chart of the tide").ends_with("at 18:00"));
    app.drag([x + width / 2.0, middle], [x + width + 40.0, middle], 0.4);
    assert!(
        value(&app, "Chart of the tide").ends_with("at 24:00"),
        "no later"
    );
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

use super::{in_light_and_dark, open, save};

#[test]
fn a_finger_reads_the_chart_until_it_lifts() {
    let mut app = open("Chart");
    app.settle();
    let [x, y, width, height] = app.find("Chart of the tide").expect("the chart").frame;
    let middle = y + height / 2.0;
    app.press([x, middle]);
    assert!(app.find("1.1 m at 0:00").is_some());
    app.move_finger([x + width / 2.0, middle], 0.3);
    assert!(app.find("2.4 m at 12:00").is_some());
    app.move_finger([x + width + 20.0, middle], 0.3);
    assert!(app.find("1.8 m at 24:00").is_some());
    app.lift();
    assert!(app.find("Touch the chart").is_some());
}

#[test]
fn pictures() {
    in_light_and_dark("Chart", |app, look| {
        app.advance(0.6);
        save(app, &format!("chart-drawing-{look}"));
        app.settle();
        let [x, y, width, height] = app.find("Chart of the tide").expect("the chart").frame;
        app.press([x + width * 0.42, y + height / 2.0]);
        save(app, &format!("chart-{look}"));
    });
}

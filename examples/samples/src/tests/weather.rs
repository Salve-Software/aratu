use super::{center_of, in_light_and_dark, open, save};

#[test]
fn a_screen_reader_goes_from_hour_to_hour() {
    let mut app = open("Weather");
    app.settle();
    let said = |app: &aratu::Headless| app.find("Air, Water").expect("a chart").value;
    assert!(
        said(&app).starts_with("Air. Highest: 20°"),
        "{}",
        said(&app)
    );
    app.increase("Air, Water");
    app.increase("Air, Water");
    assert_eq!(said(&app), "Mon, Mar 2, 01:00: Air 9°, Water 15°");
}

#[test]
fn pictures() {
    in_light_and_dark("Weather", |app, look| {
        app.settle();
        let [x, y] = center_of(app, "Air, Water");
        app.tap_at(x, y);
        app.settle();
        save(app, &format!("weather-{look}"));
    });
}

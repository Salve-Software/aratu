use aratu_components::{Calendar, calendar};
use aratu_ui::{Date, Headless, column, safe_area, signal};

use crate::ink::{frame, middle};
use crate::phone::{USUAL, open};

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a day")
}

fn shown(calendar: impl FnOnce() -> Calendar + 'static) -> Headless {
    open(USUAL, move || {
        column().padding_edges(safe_area).child(calendar())
    })
}

fn wheel(app: &Headless, name: &str) -> String {
    app.find(name).expect("a wheel").value
}

#[test]
fn a_calendar_goes_to_the_day_that_the_app_sets() {
    let day = signal(None);
    let mut app = shown(move || calendar(day));
    day.set(Some(date(2026, 6, 3)));
    app.settle();
    let chosen = app.find("June 3, 2026");
    assert!(
        chosen.is_some_and(|day| day.state.selected),
        "it shows {:?}",
        app.read()[0]
    );
}

#[test]
fn the_wheels_of_a_calendar_go_with_its_arrows() {
    let day = signal(Some(date(2026, 1, 20)));
    let mut app = shown(move || calendar(day));
    app.tap("January 2026");
    app.settle();
    app.tap("Next month");
    app.settle();
    assert!(app.find("February 2026").is_some());
    assert_eq!(wheel(&app, "Month"), "February");
}

#[test]
fn the_wheels_of_a_calendar_stay_in_its_range() {
    let day = signal(Some(date(2026, 1, 20)));
    let range = date(2026, 1, 10)..=date(2026, 3, 3);
    let mut app = shown(move || calendar(day).range(range));
    app.tap("January 2026");
    app.settle();
    let [x, y] = middle(frame(&app, "Month"));
    app.drag([x, y], [x, y - 8.0 * 38.0], 2.0);
    app.settle();
    assert!(
        app.find("March 2026").is_some(),
        "the last month of the range"
    );
    assert_eq!(wheel(&app, "Month"), "March");
}

#[test]
fn an_arrow_that_goes_nowhere_is_off() {
    let day = signal(Some(date(2026, 1, 20)));
    let range = date(2026, 1, 10)..=date(2026, 3, 3);
    let app = shown(move || calendar(day).range(range));
    let previous = app.find("Previous month").expect("the arrow");
    assert!(previous.state.disabled, "in the first month of the range");
}

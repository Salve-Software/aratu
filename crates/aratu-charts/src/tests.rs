//! Charts as a whole, with the fingers on them.

use aratu_ui::{Date, Element, Headless, Signal, column, money, row, scroll, signal};

use crate::{Chart, chart};

type Day = (Date, f32);

fn day(at: i32) -> Date {
    Date::new(2026, 3, 2).expect("a day").add_days(at)
}

fn week() -> Vec<Day> {
    let steps = [
        4_200.0, 7_300.0, 5_100.0, 9_430.0, 8_000.0, 3_100.0, 6_100.0,
    ];
    let days = steps.into_iter().enumerate();
    days.map(|(at, steps)| (day(at as i32), steps)).collect()
}

fn bars(days: Signal<Vec<Day>>) -> Chart<Day> {
    chart(days, |day: &Day| day.0).bars("Steps", |day| day.1)
}

fn app(chart: impl FnOnce() -> Element + 'static) -> Headless {
    let mut app = Headless::new(360.0, 600.0, 2.0, move || {
        let page = scroll().padding(20.0).gap(20.0).child(chart());
        page.child(row().height(900.0).shrink(0.0).accessibility_label("Under"))
    });
    app.settle();
    app
}

fn said(app: &Headless) -> String {
    app.find("Steps").expect("the chart").value
}

fn long(days: i32) -> Vec<Day> {
    (0..days)
        .map(|at| (day(at), 10.0 + (at % 10) as f32))
        .collect()
}

#[test]
fn a_chart_of_nothing_says_so() {
    let days = signal(Vec::new());
    let mut app = app(move || {
        let chart = bars(days).written_as(|value| money(value, "BRL"));
        column().child(chart.label("Steps"))
    });
    assert_eq!(said(&app), "No data");
    app.tap_at(200.0, 120.0);
    days.set(week());
    app.settle();
    assert!(said(&app).starts_with("Highest: R$9,430.00"));
}

#[test]
fn values_go_to_their_new_places_and_rest_there() {
    let days = signal(week());
    let mut app = app(move || bars(days).into());
    let pixels = |app: &mut Headless| app.picture().pixels().into_owned();
    let before = pixels(&mut app);
    days.update(|days| days[3].1 = 1_000.0);
    app.advance(0.1);
    let on_its_way = pixels(&mut app);
    assert!(app.is_moving() && on_its_way != before);
    app.settle();
    let after = pixels(&mut app);
    assert!(after != on_its_way);
    days.update(|days| days[3].1 = 9_430.0);
    app.settle();
    assert!(pixels(&mut app) == before, "as it was");
}

#[test]
fn nothing_moves_for_who_asked_for_less_of_it() {
    let days = signal(week());
    let mut app = Headless::new(360.0, 600.0, 2.0, move || column().child(bars(days)));
    app.set_reduced_motion(true);
    app.settle();
    days.update(|days| days[3].1 = 1_000.0);
    app.advance(0.0);
    assert!(!app.is_moving());
}

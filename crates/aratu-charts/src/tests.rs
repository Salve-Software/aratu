//! Charts as a whole, with the fingers on them.

use aratu_ui::{
    Date, Element, Headless, Signal, column, inspect_screen, list, money, row, scroll, signal,
};

use crate::{Chart, Parts, bar_list, chart, donut_chart, share_bar};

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

fn scrolled(app: &Headless) -> f32 {
    20.0 + 220.0 + 20.0 - app.find("Under").expect("the rest of the page").frame[1]
}

fn said(app: &Headless) -> String {
    app.find("Steps").expect("the chart").value
}

#[test]
fn a_finger_that_goes_sideways_reads_and_one_that_goes_down_scrolls() {
    let read = signal(None);
    let mut app = app(move || bars(signal(week())).selected(read).into());
    app.press([100.0, 120.0]);
    app.move_finger([112.0, 121.0], 0.02);
    assert_eq!(read.get(), Some(1));
    app.move_finger([330.0, 160.0], 0.1);
    assert_eq!(read.get(), Some(6));
    app.lift();
    app.settle();
    assert_eq!((read.get(), scrolled(&app)), (Some(6), 0.0));
    app.drag([100.0, 200.0], [102.0, 120.0], 0.2);
    assert!(scrolled(&app) > 50.0, "{}", scrolled(&app));
    assert_eq!(read.get(), Some(6), "it stays");
}

#[test]
fn a_finger_that_is_held_reads_and_keeps_the_page_where_it_is() {
    let read = signal(None);
    let mut app = app(move || bars(signal(week())).selected(read).into());
    app.press([200.0, 120.0]);
    app.advance(0.1);
    assert_eq!(read.get(), None, "it may still scroll");
    app.advance(0.1);
    assert_eq!(read.get(), Some(3));
    app.move_finger([200.0, 60.0], 0.1);
    app.lift();
    app.settle();
    assert_eq!((read.get(), scrolled(&app)), (Some(3), 0.0));
}

#[test]
fn a_tap_reads_and_another_on_the_same_or_a_press_outside_ends_it() {
    let read = signal(None);
    let mut app = app(move || bars(signal(week())).selected(read).into());
    app.tap_at(200.0, 120.0);
    assert_eq!(read.get(), Some(3));
    app.tap_at(330.0, 120.0);
    assert_eq!(read.get(), Some(6));
    app.tap_at(330.0, 60.0);
    assert_eq!(read.get(), None);
    app.tap_at(330.0, 60.0);
    app.tap_at(200.0, 400.0);
    assert_eq!(read.get(), None);
}

#[test]
fn what_is_read_is_in_a_bubble_unless_the_app_shows_it() {
    let texts = |app: &Headless| {
        let all = inspect_screen(app.scene()).into_iter();
        all.filter(|element| element.text == "9,430").count()
    };
    let mut own = app(|| bars(signal(week())).into());
    own.tap_at(200.0, 120.0);
    assert_eq!(texts(&own), 1);
    let read = signal(None);
    let mut told = app(move || bars(signal(week())).selected(read).into());
    told.tap_at(200.0, 120.0);
    assert_eq!((read.get(), texts(&told)), (Some(3), 0));
}

#[test]
fn a_screen_reader_hears_the_whole_and_then_each_place() {
    let mut app = app(|| bars(signal(week())).into());
    let all = "Highest: 9,430, Thu, Mar 5. Lowest: 3,100, Sat, Mar 7. Last: 6,100, Sun, Mar 8";
    assert_eq!(said(&app), all);
    for expected in ["Mon, Mar 2: 4,200", "Tue, Mar 3: 7,300"] {
        app.increase("Steps");
        assert_eq!(said(&app), expected);
    }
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

fn long(days: i32) -> Vec<Day> {
    (0..days)
        .map(|at| (day(at), 10.0 + (at % 10) as f32))
        .collect()
}

#[test]
fn a_part_of_long_data_is_dragged_and_zoomed() {
    let read = signal(None);
    let mut app = app(move || {
        let chart = bars(signal(long(365))).visible(10).selected(read);
        chart.into()
    });
    app.tap_at(330.0, 120.0);
    assert_eq!(read.get(), Some(364), "the last one is at the end");
    app.drag([100.0, 120.0], [320.0, 122.0], 0.1);
    app.settle();
    app.tap_at(330.0, 120.0);
    let dragged = read.get().expect("a bar");
    assert!(dragged < 360, "{dragged}");
    app.pinch([200.0, 120.0], [160.0, 40.0], 0.0, 0.3);
    app.tap_at(80.0, 120.0);
    let first = read.get().expect("a bar");
    app.tap_at(330.0, 120.0);
    let seen = read.get().expect("a bar") - first;
    assert!((30..=45).contains(&seen), "{seen} instead of 40");
}

#[test]
fn a_step_of_a_screen_reader_goes_to_what_is_not_in_sight() {
    let read = signal(None);
    let mut app = app(move || {
        let chart = bars(signal(long(365))).visible(10).selected(read);
        chart.into()
    });
    app.increase("Steps");
    app.settle();
    assert_eq!(read.get(), Some(0));
    app.tap_at(330.0, 400.0);
    app.tap_at(60.0, 120.0);
    assert_eq!(read.get(), Some(0), "it is at the start now");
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
    let now = pixels(&mut app);
    let differences = now.iter().zip(&before).map(|(now, was)| now.abs_diff(*was));
    assert!(differences.max() <= Some(1), "as it was, but for rounding");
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

#[test]
fn a_part_that_is_tapped_is_told_and_marked() {
    let (read, list) = (signal(None), signal(None));
    let mut app = app(move || {
        let spent = vec![("Food", 20.0), ("Rent", 60.0), ("Food", 20.0)];
        let ring = donut_chart(spent.clone(), |it| *it).selected(read);
        let bars = bar_list(spent, |it| *it).selected(list);
        column()
            .child(ring)
            .child(column().accessibility_label("List").child(bars))
    });
    app.tap_at(180.0 + 80.0, 120.0);
    assert_eq!(read.get(), Some(0));
    app.tap_at(180.0 - 80.0, 120.0);
    assert_eq!(read.get(), Some(1));
    app.tap_at(180.0 - 80.0, 120.0);
    assert_eq!(read.get(), None, "a second tap ends it");
    let [x, y, _, _] = app.find("List").expect("the bars").frame;
    app.tap_at(x + 20.0, y + 10.0);
    assert_eq!(list.get(), Some(0));
}

#[test]
fn parts_of_nothing_say_so() {
    type Named = (&'static str, f32);
    let shapes: [fn(Vec<Named>) -> Parts<Named>; 3] = [
        |parts| donut_chart(parts, |part| *part),
        |parts| share_bar(parts, |part| *part),
        |parts| bar_list(parts, |part| *part),
    ];
    for shape in shapes {
        let said = app(move || shape(Vec::new()).into()).read();
        assert_eq!(said, ["No data", "Under"]);
    }
}

#[test]
fn from_right_to_left_the_first_day_is_at_the_right() {
    Headless::set_right_to_left(true);
    let read = signal(None);
    let mut app = app(move || bars(signal(week())).selected(read).into());
    app.tap_at(35.0, 120.0);
    assert_eq!(read.get(), Some(6));
    app.tap_at(270.0, 120.0);
    assert_eq!(read.get(), Some(0));
}

#[test]
fn a_new_day_comes_into_sight_at_the_end() {
    let (days, read) = (signal(long(30)), signal(None));
    let mut app = app(move || bars(days).visible(10).selected(read).into());
    days.push((day(30), 12.0));
    app.settle();
    app.tap_at(330.0, 120.0);
    assert_eq!(read.get(), Some(30));
}

#[test]
fn in_a_list_only_the_charts_that_come_with_it_come_in() {
    let position = signal(0.0);
    let of_row = |index: Signal<usize>| {
        let days = move || {
            let more = index.get() as f32;
            week()
                .into_iter()
                .map(|(day, steps)| (day, steps * more))
                .collect::<Vec<_>>()
        };
        let parts = move || vec![("Rent", 1.0 + index.get() as f32), ("Food", 1.0)];
        let bars = chart(days, |day: &Day| day.0).bars("Steps", |day| day.1);
        row()
            .child(bars)
            .child(donut_chart(parts, |part: &(&str, f32)| *part))
    };
    let rows = move || list(100, 260.0, of_row).position(position).fill();
    let mut app = Headless::new(800.0, 600.0, 2.0, rows);
    app.advance(0.1);
    assert!(app.is_moving(), "those that are there first come in");
    app.settle();
    for place in [300.0, 5_000.0, 5_300.0] {
        position.set(place);
        app.advance(0.02);
        assert!(!app.is_moving(), "at {place}");
    }
}

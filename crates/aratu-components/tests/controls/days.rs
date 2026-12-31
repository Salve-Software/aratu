//! What a calendar shows for each day beside its number.

use aratu_components::{Calendar, DayLook, calendar, calendar_view, theme};
use aratu_ui::{Appearance, Date, Headless, Rgba, Role, Time, column, one_of, safe_area, signal};

use crate::ink::{bounds, contrast, frame, middle, pixel_at};
use crate::phone::{Phone, SMALL, USUAL, enlarge, open};

const TO_MIDDLE: f32 = 19.0;
const RADIUS: f32 = 18.0;
const RED: Rgba = Rgba::hex(0xd1495b);

fn date(month: u8, day: u8) -> Date {
    Date::new(2026, month, day).expect("a day")
}

fn name(day: u8) -> String {
    date(1, day).written("EEEE d MMMM y")
}

fn shown_on(phone: Phone, calendar: impl FnOnce() -> Calendar + 'static) -> Headless {
    open(phone, move || {
        column().padding_edges(safe_area).child(calendar())
    })
}

fn shown(calendar: impl FnOnce() -> Calendar + 'static) -> Headless {
    shown_on(USUAL, calendar)
}

// The middle of the number of a day of January.
fn center(app: &Headless, day: u8) -> [f32; 2] {
    let [x, y, width, _] = frame(app, &name(day));
    [x + width / 2.0, y + TO_MIDDLE]
}

fn on_the_20th(look: impl Fn() -> DayLook + 'static) -> impl Fn(Date) -> DayLook + 'static {
    move |day| {
        if day.day() == 20 {
            look()
        } else {
            DayLook::plain()
        }
    }
}

#[test]
fn a_ring_goes_as_far_as_the_day_got() {
    let mut app = shown(|| calendar_view(on_the_20th(|| DayLook::ring(0.5))));
    let [x, y] = center(&app, 20);
    let along = RADIUS - 1.5;
    let [right, left] = [x + along, x - along].map(|x| pixel_at(&mut app, [x, y]));
    assert_eq!(right, theme::accent().0, "clockwise from the top");
    assert_ne!(left, theme::accent().0);
    assert_ne!(
        left,
        theme::background().0,
        "what is left to do is seen too"
    );
}

#[test]
fn the_number_of_a_day_is_read_on_each_color() {
    for color in [0xd1495b, 0x2f6fde, 0xe0a100, 0x000000, 0xffffff, 0x7a7a86] {
        for opacity in [0.2, 0.5, 0.8, 1.0] {
            let color = Rgba::hex(color).with_opacity(opacity);
            let look = move || DayLook::filled().color(color);
            let mut app = shown(move || calendar_view(on_the_20th(look)));
            for appearance in [Appearance::Light, Appearance::Dark] {
                app.set_appearance(appearance);
                app.settle();
                let [x, y] = center(&app, 20);
                let contrast = contrast(&mut app, [x - 11.0, y - 9.0, 22.0, 18.0]);
                assert!(contrast >= 4.4, "{color:?}, {appearance:?}: {contrast}");
            }
        }
    }
}

#[test]
fn only_the_day_that_changed_is_drawn_again() {
    let done = signal(0.2);
    let mut app = shown(move || calendar_view(on_the_20th(move || DayLook::ring(done.get()))));
    app.settle();
    app.heaviest_frame();
    done.set(0.6);
    app.settle();
    let work = app.heaviest_frame();
    assert_eq!((work.elements, work.texts), (0, 0), "{work}");
    assert!(work.closures <= 6, "{work}");
    assert_eq!(app.find(&name(20)).expect("the day").value, "60%");
}

#[test]
fn a_calendar_that_only_shows_has_no_day_to_choose() {
    let mut app = shown(|| calendar_view(|_| DayLook::plain()));
    let before = app.find(&name(20)).expect("the day");
    assert_eq!(before.role, Role::Text);
    app.tap(&name(20));
    app.settle();
    assert_eq!(app.find(&name(20)), Some(before));
    app.tap("Next month");
    app.settle();
    assert!(app.find("Saturday, February 28, 2026").is_some());
}

#[test]
fn a_calendar_that_ends_today_goes_on_with_the_day() {
    let looks = |_| DayLook::ring(0.5);
    let mut app = open(USUAL, move || {
        one_of(Date::today, move |today| {
            calendar_view(looks).range(date(1, 1)..=today).into()
        })
    });
    for today in [16, 17] {
        app.set_local_time(date(1, today), Time::default());
        app.settle();
        let shown = [today, today + 1].map(|day| app.find(&name(day)).expect("the day").value);
        assert_eq!(shown, ["50%", ""], "on the {today}th");
    }
}

#[test]
fn a_band_goes_from_its_first_day_to_its_last() {
    let last = signal(16);
    let mut app = shown(move || {
        calendar(signal(None)).looks(move |day| {
            if (13..=last.get()).contains(&day.day()) {
                DayLook::plain().band(RED)
            } else {
                DayLook::plain()
            }
        })
    });
    let mut edges = move |last| {
        app.settle();
        let ([first, y], [end, _]) = (center(&app, 13), center(&app, last));
        let row = [0.0, y - 2.0, 390.0, 4.0];
        let [x, _, width, _] = bounds(&mut app, row, |pixel| pixel == RED.0).expect("a band");
        [x - (first - RADIUS), x + width - (end + RADIUS)]
    };
    let is_right = |edges: [f32; 2]| edges.iter().all(|edge| edge.abs() <= 1.0);
    let short = edges(16);
    last.set(18);
    let long = edges(18);
    assert!(is_right(short) && is_right(long), "{short:?}, {long:?}");
}

#[test]
fn a_band_that_goes_on_in_another_week_is_seen_in_both() {
    let stay = |day: Date| {
        let is_there = (17..=20).contains(&day.day());
        let look = DayLook::plain();
        if is_there { look.band(RED) } else { look }
    };
    let mut app = shown(move || calendar_view(stay));
    let beside = |app: &mut Headless, day| {
        let [x, y] = center(app, day);
        pixel_at(app, [x, y + 12.0]) == RED.0
    };
    let days = [16, 17, 18, 19, 20, 21].map(|day| beside(&mut app, day));
    assert_eq!(days, [false, true, true, true, true, false]);
}

#[test]
fn a_day_that_is_booked_cannot_be_chosen() {
    let day = signal(None);
    let is_booked = signal(true);
    let look = move || {
        let look = DayLook::plain().text("€80");
        if is_booked.get() {
            look.disabled()
        } else {
            look
        }
    };
    let mut app = shown(move || calendar(day).looks(on_the_20th(look)));
    app.tap(&name(20));
    assert_eq!(day.get(), None);
    assert!(app.find(&name(20)).expect("the day").state.disabled);
    is_booked.set(false);
    app.settle();
    app.tap(&name(20));
    app.settle();
    assert_eq!(day.get(), Some(date(1, 20)));
    let found = app.find(&name(20)).expect("the day");
    assert!(found.state.selected && !found.state.disabled);
}

#[test]
fn a_day_out_of_the_range_shows_only_its_number() {
    let until = date(1, 15);
    let looks = move |day| {
        assert!(day <= until, "{day} was asked for");
        DayLook::ring(1.0)
    };
    let app = shown(move || calendar_view(looks).range(date(1, 1)..=until));
    let told = [15, 16].map(|day| app.find(&name(day)).expect("a day"));
    assert_eq!(told.each_ref().map(|day| &*day.value), ["100%", ""]);
    assert_eq!(told.map(|day| day.state.disabled), [false, true]);
}

#[test]
fn a_screen_reader_says_what_a_day_shows() {
    let looks = |day: Date| match day.day() {
        1 => DayLook::ring(0.667),
        2 => DayLook::ring(0.5).text("€80"),
        3 => DayLook::ring(0.5).label("1 of 2 done"),
        4 => DayLook::filled().dot(RED).label("Two meetings"),
        _ => DayLook::plain(),
    };
    let app = shown(move || calendar_view(looks));
    let said = [1, 2, 3, 4, 5].map(|day| app.find(&name(day)).expect("a day").value);
    assert_eq!(said, ["67%", "50%, €80", "1 of 2 done", "Two meetings", ""]);
}

#[test]
fn the_month_that_is_shown_is_known_and_can_be_set() {
    let month = signal(date(3, 20));
    let range = date(1, 1)..=date(6, 30);
    let mut app = shown(move || {
        let view = calendar_view(|_| DayLook::plain());
        view.range(range).month(month)
    });
    assert!(app.find("March 2026").is_some());
    assert_eq!(month.get(), date(3, 20), "it is of that month already");
    app.tap("Next month");
    app.settle();
    assert_eq!(month.get(), date(4, 1));
    month.set(date(1, 9));
    app.settle();
    assert!(app.find("January 2026").is_some() && month.get() == date(1, 9));
    month.set(date(12, 24));
    app.settle();
    assert!(app.find("June 2026").is_some(), "the last one of the range");
    assert_eq!(month.get(), date(6, 1));
}

#[test]
fn the_words_of_two_days_do_not_touch() {
    let looks = |_| DayLook::plain().text("€ 12,500");
    let mut app = shown_on(SMALL, move || calendar_view(looks));
    enlarge(&mut app, 2.0);
    app.settle();
    let ground = theme::background().0;
    for day in 12..=17 {
        let [x, y, width, height] = frame(&app, &name(day));
        let between = [x + width - 1.0, y, 2.0, height];
        let ink = bounds(&mut app, between, |pixel| pixel != ground);
        assert_eq!(ink, None, "after the {day}th");
    }
}

#[test]
#[cfg_attr(
    not(target_vendor = "apple"),
    ignore = "it is about the fonts of an iPhone"
)]
fn a_calendar_is_as_tall_while_its_month_is_chosen() {
    let mut app = open(USUAL, || {
        let calendar = calendar_view(|_| DayLook::ring(0.4));
        let after = aratu_ui::text("After");
        column()
            .padding_edges(safe_area)
            .child(calendar)
            .child(after)
    });
    let before = middle(frame(&app, "After"))[1];
    app.tap("January 2026");
    app.settle();
    let now = middle(frame(&app, "After"))[1];
    assert!((before - now).abs() <= 2.0, "{before}, then {now}");
}

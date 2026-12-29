use std::time::Duration;

use crate::{
    Date, Headless, Locale, Moment, Time, column, money, number, percent, row, signal, text,
};

fn day() -> Date {
    "2026-01-15".parse().expect("a Thursday")
}

fn opened_in(tag: &str) -> Headless {
    Headless::set_locale(tag);
    Headless::new(100.0, 100.0, 1.0, || row().fill())
}

#[test]
fn a_day_is_written_by_the_parts_that_are_named() {
    let _app = opened_in("en");
    for (parts, written) in [
        ("EEEE d MMMM", "Thursday, January 15"),
        ("MMMM d, EEEE", "Thursday, January 15"),
        ("EEE, d MMM", "Thu, Jan 15"),
        ("d MMMM y", "January 15, 2026"),
        ("dd/MM/yyyy", "01/15/2026"),
        ("yMd", "1/15/2026"),
        ("MMMM y", "January 2026"),
        ("EEEEE", "T"),
        ("d", "15"),
        ("EEE d", "15 Thu"),
        ("yy", "26"),
    ] {
        assert_eq!(day().written(parts), written, "{parts}");
    }
}

#[test]
fn a_week_begins_where_the_calendar_of_the_user_does() {
    for (first_weekday, begins) in [(0, "2026-01-12"), (6, "2026-01-11"), (3, "2026-01-15")] {
        Headless::set_locale(Locale {
            first_weekday,
            ..Locale::from("en")
        });
        let _app = Headless::new(100.0, 100.0, 1.0, || row().fill());
        assert_eq!(day().start_of_week().to_string(), begins);
    }
}

#[test]
fn a_time_is_written_as_the_clock_of_the_user_shows_it() {
    let times = [(0, 5), (7, 30), (12, 0), (19, 45)];
    let times = times.map(|(hour, minute)| Time::new(hour, minute).expect("a time"));
    let _app = opened_in("en");
    let of_24_hours = ["00:05", "07:30", "12:00", "19:45"];
    assert_eq!(times.map(Time::written), of_24_hours);
    assert_eq!(Moment::now().written("d MMM HH:mm"), "Jan 15, 10:00");
    Headless::set_locale(Locale {
        uses_24_hours: false,
        ..Locale::default()
    });
    let _app = Headless::new(100.0, 100.0, 1.0, || row().fill());
    let of_12_hours = ["12:05 AM", "7:30 AM", "12:00 PM", "7:45 PM"];
    assert_eq!(times.map(Time::written), of_12_hours);
    assert_eq!(
        Moment::now().written("H:mm"),
        "10:00 AM",
        "whatever is asked for"
    );
}

// Which kind of space it is changes from one version of the systems to the next.
#[cfg(target_vendor = "apple")]
fn spaced(text: &str) -> String {
    text.replace(['\u{a0}', '\u{202f}'], " ")
}

#[cfg(target_vendor = "apple")]
#[test]
fn each_language_has_its_order_its_words_and_its_digits() {
    let time = Time::new(19, 5).expect("a time");
    for (tag, long, short, at) in [
        ("en-GB", "Thursday 15 January", "15 Jan 2026", "19:05"),
        ("en-US", "Thursday, January 15", "Jan 15, 2026", "7:05 PM"),
        (
            "pt-BR",
            "quinta-feira, 15 de janeiro",
            "15 de jan. de 2026",
            "19:05",
        ),
        ("de-DE", "Donnerstag, 15. Januar", "15. Jan. 2026", "19:05"),
        ("ru-RU", "четверг, 15 января", "15 янв. 2026 г.", "19:05"),
        ("ja-JP", "1月15日 木曜日", "2026年1月15日", "19:05"),
        ("ar-EG", "الخميس، ١٥ يناير", "١٥ يناير، ٢٠٢٦", "٧:٠٥ م"),
        ("th-TH", "วันพฤหัสบดีที่ 15 มกราคม", "15 ม.ค. 2569", "19:05"),
    ] {
        let _app = opened_in(tag);
        assert_eq!(spaced(&day().written("EEEE d MMMM")), long, "{tag}");
        assert_eq!(spaced(&day().written("d MMM y")), short, "{tag}");
        assert_eq!(spaced(&time.written()), at, "{tag}");
    }
    let _app = opened_in("ru-RU");
    let month = spaced(&day().written("MMMM y"));
    assert_eq!(month, "январь 2026 г.", "with no day");
}

#[cfg(target_vendor = "apple")]
#[test]
fn each_language_writes_numbers_and_money_in_its_way() {
    for (tag, real, whole, part, price) in [
        ("en-US", "1,234.5", "1,234,567", "26%", "€9.90"),
        ("pt-BR", "1.234,5", "1.234.567", "26%", "€ 9,90"),
        ("de-DE", "1.234,5", "1.234.567", "26 %", "9,90 €"),
        ("es-ES", "1234,5", "1.234.567", "26 %", "9,90 €"),
        ("hi-IN", "1,234.5", "12,34,567", "26%", "€9.90"),
        ("tr-TR", "1.234,5", "1.234.567", "%26", "€9,90"),
        ("fa-IR", "۱٬۲۳۴٫۵", "۱٬۲۳۴٬۵۶۷", "۲۶٪", "\u{200e}€۹٫۹۰"),
    ] {
        let _app = opened_in(tag);
        assert_eq!(number(1_234.5, 1), real, "{tag}");
        assert_eq!(number(1_234_567, 0), whole, "{tag}");
        assert_eq!(spaced(&percent(0.256)), part, "{tag}");
        assert_eq!(spaced(&money(9.9, "EUR")), price, "{tag}");
    }
}

#[test]
fn money_has_the_decimals_of_its_currency() {
    let _app = opened_in("en");
    let written = [
        money(1_234.5, "USD"),
        money(-9.99, "EUR"),
        money(1_200, "JPY"),
        money(3, "KWD"),
        money(9.9_f32, "BRL"),
    ];
    assert_eq!(
        written,
        ["$1,234.50", "-€9.99", "¥1,200", "KWD\u{a0}3.000", "R$9.90"]
    );
}

#[test]
fn the_days_around_today_have_a_name() {
    let app = || {
        let days = [-2, -1, 0, 1, 2].map(|days| Date::today().add_days(days));
        let shown = days.map(|day| text(move || day.written_from_today("EEE d MMM")));
        column().children(shown)
    };
    let mut app = Headless::new(400.0, 400.0, 1.0, app);
    let expected = [
        "Tue, Jan 13",
        "Yesterday",
        "Today",
        "Tomorrow",
        "Sat, Jan 17",
    ];
    assert_eq!(app.read(), expected);
    app.set_local_time(day().add_days(1), Time::default());
    let expected = [
        "Tue, Jan 13",
        "Wed, Jan 14",
        "Yesterday",
        "Today",
        "Tomorrow",
    ];
    assert_eq!(app.read(), expected, "it is the next day");
}

#[test]
fn what_came_a_while_ago_says_so_as_time_passes() {
    let runs = signal(0);
    let mut app = Headless::new(400.0, 400.0, 1.0, move || {
        let sent = Moment::now();
        let shown = move || {
            runs.set(runs.get_untracked() + 1);
            sent.written_from_now()
        };
        column().child(text(shown))
    });
    assert_eq!(app.read(), ["Now"]);
    app.advance(44.0);
    assert_eq!((app.read()[0].as_str(), runs.get()), ("Now", 1));
    for (seconds, expected) in [
        (2.0, "1 minute ago"),
        (75.0, "2 minutes ago"),
        (57.0 * 60.0, "59 minutes ago"),
        (60.0, "1 hour ago"),
        (3_600.0, "2 hours ago"),
    ] {
        app.advance(seconds);
        assert_eq!(app.read(), [expected]);
    }
    assert!(runs.get() < 65, "once a minute at most: {}", runs.get());
}

#[test]
fn a_moment_is_as_far_as_its_unit_tells() {
    let _app = opened_in("en");
    let now = Moment::now();
    let from_now = |seconds: i64| {
        let distance = Duration::from_secs(seconds.unsigned_abs());
        let moment = if seconds < 0 {
            now - distance
        } else {
            now + distance
        };
        moment.written_from_now()
    };
    let (hour, day) = (3_600, 86_400);
    for (seconds, expected) in [
        (0, "Now"),
        (90, "In 1 minute"),
        (3 * hour, "In 3 hours"),
        (day, "Tomorrow"),
        (-23 * hour, "23 hours ago"),
        (-day, "Yesterday"),
        (-6 * day, "6 days ago"),
        (-7 * day, "1 week ago"),
        (-45 * day, "1 month ago"),
        (-800 * day, "2 years ago"),
    ] {
        assert_eq!(from_now(seconds), expected);
    }
}

#[test]
fn a_list_of_messages_says_briefly_when_each_came() {
    let _app = opened_in("en");
    let at = |text: &str| -> Moment { text.parse().expect("a moment") };
    let written = [
        at("2026-01-15T08:05:00Z"),
        at("2026-01-14T23:00:00Z"),
        at("2026-01-16T09:00:00Z"),
        at("2026-01-10T09:00:00Z"),
        at("2026-01-03T09:00:00Z"),
        at("2025-12-24T09:00:00Z"),
    ];
    let expected = [
        "08:05",
        "Yesterday",
        "Tomorrow",
        "Saturday",
        "Jan 3",
        "Dec 24, 2025",
    ];
    assert_eq!(written.map(Moment::written_briefly), expected);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "`YYYY` in \"dd-MM-YYYY\" is no part of a day")]
fn a_part_of_another_library_is_told() {
    let _app = opened_in("en");
    let _ = day().written("dd-MM-YYYY");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "\"€\" is no currency")]
fn a_currency_is_known_by_its_letters() {
    let _ = money(9.9, "€");
}

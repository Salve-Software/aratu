//! How days and numbers are written in English, for tests and for systems that do not tell.

use super::days::Asked;
use super::numbers::NumberStyle;
use super::relative::Unit;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const SIGNS_OF_MONEY: [(&str, &str); 14] = [
    ("USD", "$"),
    ("EUR", "€"),
    ("GBP", "£"),
    ("JPY", "¥"),
    ("INR", "₹"),
    ("KRW", "₩"),
    ("BRL", "R$"),
    ("CNY", "CN¥"),
    ("MXN", "MX$"),
    ("CAD", "CA$"),
    ("AUD", "A$"),
    ("ILS", "₪"),
    ("VND", "₫"),
    ("PHP", "₱"),
];
const WITHOUT_CENTS: [&str; 12] = [
    "BIF", "CLP", "DJF", "GNF", "JPY", "KRW", "PYG", "RWF", "UGX", "VND", "XAF", "XOF",
];
const WITH_THREE_DECIMALS: [&str; 6] = ["BHD", "JOD", "KWD", "LYD", "OMR", "TND"];

pub(super) fn names(part: &str) -> Vec<String> {
    let names = match part.chars().next() {
        Some('M' | 'L') => &MONTHS[..],
        Some('E' | 'c') => &WEEKDAYS[..],
        _ => return vec!["AM".into(), "PM".into()],
    };
    let letters = match part.len() {
        3 => 3,
        5 => 1,
        _ => usize::MAX,
    };
    let shortened = |name: &&str| name.chars().take(letters).collect();
    names.iter().map(shortened).collect()
}

pub(super) fn pattern(asked: Asked, uses_24_hours: bool) -> String {
    let run = |letter: &str, count: usize| letter.repeat(count);
    let year = if asked.year == 2 {
        2
    } else {
        asked.year.min(1)
    };
    let parts = [
        run("M", asked.month),
        run("d", asked.day),
        run("y", year),
        run("E", asked.weekday),
    ];
    let [month, day, year, weekday] = parts;
    let joined = |parts: &[&str], sign: &str| {
        let parts = parts.iter().copied().filter(|part| !part.is_empty());
        parts.collect::<Vec<_>>().join(sign)
    };
    let date = match (asked.month, asked.day) {
        (1 | 2, _) => joined(&[&month, &day, &year], "/"),
        (_, 0) => joined(&[&month, &year], " "),
        _ => joined(&[&joined(&[&month, &day], " "), &year], ", "),
    };
    let time = match (asked.has_time, uses_24_hours) {
        (false, _) => "",
        (true, true) => "HH:mm",
        (true, false) => "h:mm a",
    };
    let is_day_of_the_week = asked.month == 0 && asked.day > 0;
    let date = if is_day_of_the_week {
        joined(&[&date, &weekday], " ")
    } else {
        joined(&[&weekday, &date], ", ")
    };
    joined(&[&date, time], ", ")
}

pub(super) fn number_style(unit: &str) -> NumberStyle {
    let sign = SIGNS_OF_MONEY.iter().find(|(code, _)| *code == unit);
    let before = match (unit, sign) {
        ("" | "%", _) => String::new(),
        (_, Some((_, sign))) => (*sign).to_owned(),
        _ => format!("{unit}\u{a0}"),
    };
    let after = if unit == "%" { "%" } else { "" };
    let decimals = match unit {
        "" | "%" => 0,
        _ if WITHOUT_CENTS.contains(&unit) => 0,
        _ if WITH_THREE_DECIMALS.contains(&unit) => 3,
        _ => 2,
    };
    NumberStyle {
        zero: '0',
        decimal: ".".into(),
        group: ",".into(),
        group_sizes: [3, 3],
        least_grouped: 4,
        around: [
            [before.clone(), after.to_owned()],
            [format!("-{before}"), after.to_owned()],
        ],
        decimals,
    }
}

pub(super) fn distance(count: i32, unit: Unit) -> String {
    let name = unit.name();
    match (unit, count) {
        (Unit::Second, 0) => "Now".into(),
        (Unit::Day, 0) => "Today".into(),
        (Unit::Day, -1) => "Yesterday".into(),
        (Unit::Day, 1) => "Tomorrow".into(),
        (_, 0) => format!("This {name}"),
        (_, 1) => format!("In 1 {name}"),
        (_, -1) => format!("1 {name} ago"),
        (_, count) if count > 0 => format!("In {count} {name}s"),
        (_, count) => format!("{} {name}s ago", -count),
    }
}

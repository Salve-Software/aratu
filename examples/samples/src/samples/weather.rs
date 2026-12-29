//! The weather of two days hour by hour, as lines and bars, and of the week in rows with small lines.

use aratu::charts::{chart, sparkline};
use aratu::prelude::*;

#[derive(Clone, PartialEq)]
struct Hour {
    at: Moment,
    air: f32,
    water: f32,
    rain: Option<f32>,
}

pub(crate) fn sample() -> Element {
    let hours = hours();
    let warmth = chart(hours.clone(), |hour| hour.at)
        .line("Air", |hour| hour.air)
        .line("Water", |hour| hour.water)
        .smooth()
        .written_as(degrees);
    let rain = chart(hours, |hour| hour.at)
        .bars("Rain", |hour| hour.rain)
        .written_as(|liters| format!("{} mm", number(liters, 1)))
        .height(150.0);
    let rows = (0..5).map(day_row);
    page("Weather")
        .child(card().child(heading("Today and tomorrow")).child(warmth))
        .child(card().child(heading("Rain")).child(rain))
        .child(card().children(rows))
        .into()
}

fn degrees(value: f64) -> String {
    format!("{}°", number(value, 0))
}

fn monday() -> Date {
    Date::new(2026, 3, 2).expect("a day")
}

fn air_at(hour: i32) -> f32 {
    let of_day = (hour as f32 - 9.0) / 24.0 * std::f32::consts::TAU;
    14.0 + 5.5 * of_day.sin() + (hour as f32 * 1.3).cos() * 0.6
}

fn hours() -> Vec<Hour> {
    let hour = |at: i32| {
        let time = Time::new((at % 24) as u8, 0).unwrap_or_default();
        let shower = (at - 20) as f32;
        Hour {
            at: Moment::at(monday().add_days(at / 24), time),
            air: air_at(at),
            water: 15.2 + (at as f32 / 9.0).sin() * 0.7,
            rain: (12..30)
                .contains(&at)
                .then(|| (6.0 - shower * shower / 9.0).max(0.2)),
        }
    };
    (0..48).map(hour).collect()
}

fn day_row(at: i32) -> ListRow {
    let warmth: Vec<f32> = (0..24)
        .map(|hour| air_at(hour + at * 25) - at as f32)
        .collect();
    let [low, high] = [f32::min, f32::max].map(|farthest| {
        let ends = warmth.iter().copied().reduce(farthest);
        degrees(ends.unwrap_or_default().into())
    });
    list_row(monday().add_days(at).written("EEEE"))
        .subtitle(format!("{low} to {high}"))
        .trailing(Element::from(sparkline(warmth)).width(96.0))
}

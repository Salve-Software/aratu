//! How somebody slept: a bar of parts for each night, which a finger reads into the title, and the parts
//! of all of them together.

use aratu::charts::{chart, share_bar};
use aratu::prelude::*;

#[derive(Clone, Copy, PartialEq)]
struct Night {
    date: Date,
    deep: f32,
    dreams: f32,
    light: f32,
}

impl Night {
    fn hours(self) -> f32 {
        self.deep + self.dreams + self.light
    }
}

const HOURS: [[f32; 3]; 7] = [
    [1.4, 1.6, 4.2],
    [1.1, 1.3, 3.6],
    [1.7, 1.9, 4.4],
    [0.9, 1.0, 3.1],
    [1.5, 1.8, 4.0],
    [1.8, 2.1, 5.2],
    [1.6, 2.0, 4.9],
];

pub(crate) fn sample() -> Element {
    let (nights, read) = (nights(), signal(None));
    let mean = nights.iter().map(|night| night.hours()).sum::<f32>() / nights.len() as f32;
    let all: [f32; 3] = std::array::from_fn(|part| HOURS.iter().map(|night| night[part]).sum());
    let shown = nights.clone();
    let night = memo(move || read.get().map(|at: usize| shown[at]));
    let hours = move || written(night.get().map_or(mean, Night::hours).into());
    let when = move || match night.get() {
        Some(night) => night.date.written("EEEE d MMMM"),
        None => "On average".to_owned(),
    };
    let by_night = chart(nights, |night| night.date)
        .bars("Deep", |night| night.deep)
        .bars("Dreams", |night| night.dreams)
        .bars("Light", |night| night.light)
        .stacked()
        .written_as(written)
        .selected(read);
    let parts = vec![("Deep", all[0]), ("Dreams", all[1]), ("Light", all[2])];
    let parts = share_bar(parts, |part| *part).written_as(written);
    let told = column().child(caption(when)).child(title(hours));
    page("Sleep")
        .child(card().child(told).child(by_night))
        .child(card().child(heading("This week")).child(parts))
        .into()
}

fn nights() -> Vec<Night> {
    let monday = Date::new(2026, 3, 2).expect("a day");
    let night = |at: usize| {
        let [deep, dreams, light] = HOURS[at];
        Night {
            date: monday.add_days(at as i32),
            deep,
            dreams,
            light,
        }
    };
    (0..HOURS.len()).map(night).collect()
}

fn written(hours: f64) -> String {
    let minutes = (hours * 60.0).round() as u32;
    match (minutes / 60, minutes % 60) {
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes:02}"),
    }
}

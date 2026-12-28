//! What a chart says in words: of one place, and of all.

use crate::calendar::{SECONDS_OF_A_DAY, day_and_time, day_of, first_day_of};
use crate::data::{Data, Unit};
use crate::look::{Look, written_plainly};
use crate::words::Word;

const DAYS_WITHOUT_A_YEAR: f64 = 300.0;

pub(crate) fn place(data: &Data, row: usize) -> String {
    let at = data.at[row];
    let [first, last] = data.reach();
    let length = last - first;
    match data.unit {
        Unit::Names => data
            .names
            .get(at as usize)
            .map(ToString::to_string)
            .unwrap_or_default(),
        Unit::Numbers => written_plainly(at),
        Unit::Months => first_day_of(at).written("MMMM y"),
        Unit::Days if length > DAYS_WITHOUT_A_YEAR => day_of(at).written("d MMM y"),
        Unit::Days => day_of(at).written("EEE d MMM"),
        Unit::Seconds => {
            let (day, time) = day_and_time(at);
            if length <= SECONDS_OF_A_DAY {
                time.written()
            } else {
                format!("{}, {}", day.written("EEE d MMM"), time.written())
            }
        }
    }
}

pub(crate) fn value(look: &Look, data: &Data, series: usize, row: usize) -> Option<String> {
    let own = data.series[series].own(row);
    (!own.is_nan()).then(|| look.written(own))
}

pub(crate) fn one(look: &Look, data: &Data, row: usize) -> String {
    let values = look.series.iter().enumerate().filter_map(|(at, series)| {
        let value = value(look, data, at, row)?;
        Some(if look.series.len() > 1 {
            format!("{} {value}", series.name)
        } else {
            value
        })
    });
    format!(
        "{}: {}",
        place(data, row),
        values.collect::<Vec<_>>().join(", ")
    )
}

pub(crate) fn ends_without_places(look: &Look, data: &Data) -> String {
    let ends = ends_of(look, data, 0).into_iter().flatten();
    let ends = ends.map(|(word, value, _)| format!("{}: {value}", word.text()));
    ends.collect::<Vec<_>>().join(". ")
}

fn ends_of(look: &Look, data: &Data, series: usize) -> Option<[(Word, String, usize); 3]> {
    let values = &data.series[series];
    let known = || (0..data.len()).filter(|row| !values.own(*row).is_nan());
    let by_value = |one: &usize, other: &usize| values.own(*one).total_cmp(&values.own(*other));
    let ends = [
        (Word::Highest, known().max_by(by_value)?),
        (Word::Lowest, known().min_by(by_value)?),
        (Word::Last, known().next_back()?),
    ];
    Some(ends.map(|(word, row)| (word, look.written(values.own(row)), row)))
}

pub(crate) fn all(look: &Look, data: &Data) -> String {
    if data.is_empty() {
        return Word::NoData.text().to_owned();
    }
    let of_series = look.series.iter().enumerate().filter_map(|(at, series)| {
        let ends = ends_of(look, data, at)?
            .map(|(word, value, row)| format!("{}: {value}, {}", word.text(), place(data, row)));
        let ends = ends.join(". ");
        let has_names = look.series.len() > 1;
        Some(if has_names {
            format!("{}. {ends}", series.name)
        } else {
            ends
        })
    });
    of_series.collect::<Vec<_>>().join(". ")
}

//! What is written under a chart: days, times, names and numbers, as many as have room.

use aratu_ui::{locale, number, untrack};

use crate::calendar::{
    DAYS_OF_A_WEEK, MONTHS_OF_A_YEAR, SECONDS_OF_A_DAY, SHORTEST_MONTH, day_and_time, day_of,
    days_of, first_day_of, is_january, month_of,
};
use crate::data::{Data, Unit};
use crate::look::written_plainly;
use crate::steps::Steps;

// The first of January 1970 was a Thursday, and weeks are counted from Monday here.
const WEEKDAY_OF_DAY_ZERO: f64 = 3.0;
const SECONDS: [f64; 10] = [
    60.0, 300.0, 600.0, 900.0, 1_800.0, 3_600.0, 7_200.0, 10_800.0, 21_600.0, 43_200.0,
];
const DAYS_OF_A_FORTNIGHT: [f64; 5] = [1.0, 2.0, 3.0, 4.0, 7.0];
const DAYS: [f64; 4] = [1.0, 2.0, 7.0, 14.0];
const MONTHS: [f64; 11] = [
    1.0, 2.0, 3.0, 6.0, 12.0, 24.0, 60.0, 120.0, 240.0, 600.0, 1_200.0,
];
const ROWS: [f64; 16] = [
    1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 15.0, 20.0, 30.0, 50.0, 100.0, 200.0, 500.0, 1_000.0,
];
const MOST_NUMBERS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Label {
    pub(crate) at: f64,
    pub(crate) text: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Every {
    Rows(f64),
    Seconds(f64),
    Days(f64),
    Months(f64),
    Numbers(Steps),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DayStyle {
    Weekday,
    Initial,
    Day,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Way {
    every: Every,
    days: DayStyle,
}

// The ways to write the places of a reach, from the closest labels to those that are farthest apart.
pub(crate) fn ways(data: &Data, reach: [f64; 2], most: usize) -> Vec<Way> {
    let length = reach[1] - reach[0];
    let day = length_of_a_day(data.unit);
    let days = if length < DAYS_OF_A_WEEK * 2.0 * day {
        &DAYS_OF_A_FORTNIGHT[..]
    } else {
        &DAYS
    };
    let has_room = |step: f64| length / step <= most as f64;
    let every: Vec<Every> = match (data.band, data.unit) {
        (Some(band), unit) => {
            let usual = match unit {
                Unit::Days if band == 1.0 => days,
                Unit::Months if band == 1.0 => &MONTHS,
                _ => &ROWS,
            };
            let useful = usual.partition_point(|rows| band * rows < length) + 1;
            let rows = usual.iter().take(useful).copied();
            let rows = rows.filter(|rows| has_room(band * rows));
            rows.map(Every::Rows).collect()
        }
        (None, Unit::Numbers) => {
            let counts = (2..=most.clamp(2, MOST_NUMBERS)).rev();
            let mut steps: Vec<Steps> = counts.map(|most| Steps::inside(reach, most)).collect();
            steps.dedup();
            steps.into_iter().map(Every::Numbers).collect()
        }
        (None, unit) => {
            let seconds = SECONDS.into_iter().filter(|_| unit == Unit::Seconds);
            let seconds = seconds.filter(|step| has_room(*step)).map(Every::Seconds);
            let days = days.iter().filter(|days| has_room(*days * day));
            let months = MONTHS.into_iter();
            let months = months.filter(|months| has_room(months * SHORTEST_MONTH * day));
            let days = days.copied().map(Every::Days);
            seconds
                .chain(days)
                .chain(months.map(Every::Months))
                .collect()
        }
    };
    let is_a_week = data.len() > 1 && length <= DAYS_OF_A_WEEK * day;
    let styles = |every: Every| {
        let is_each = matches!(every, Every::Days(1.0) | Every::Rows(1.0));
        let styles: &[DayStyle] = match (is_a_week, is_each && data.unit == Unit::Days) {
            (true, true) => &[DayStyle::Weekday, DayStyle::Initial],
            (true, false) => &[DayStyle::Weekday],
            (false, _) => &[DayStyle::Day],
        };
        styles.iter().map(move |days| Way { every, days: *days })
    };
    every.into_iter().flat_map(styles).collect()
}

fn length_of_a_day(unit: Unit) -> f64 {
    if unit == Unit::Seconds {
        SECONDS_OF_A_DAY
    } else {
        1.0
    }
}

fn multiples([first, last]: [f64; 2], step: f64, rest: f64) -> impl Iterator<Item = f64> {
    let from = ((first - rest) / step - 1e-9).ceil() as i64;
    let to = ((last - rest) / step + 1e-9).floor() as i64;
    (from..=to).map(move |at| at as f64 * step + rest)
}

impl Way {
    pub(crate) fn labels(self, data: &Data, reach: [f64; 2]) -> Vec<Label> {
        let begins = reach[0] <= data.reach()[0];
        let is_long = reach[1] - reach[0] > length_of_a_day(data.unit);
        let places = self.places(data, reach).into_iter().enumerate();
        let label = |(index, at)| Label {
            at,
            text: self.written(data, at, index == 0 && begins, is_long),
        };
        places.map(label).collect()
    }

    fn places(self, data: &Data, reach: [f64; 2]) -> Vec<f64> {
        let day = length_of_a_day(data.unit);
        let in_days = reach.map(|end| end / day);
        match self.every {
            Every::Rows(rows) => rows_in(data, rows, reach),
            Every::Numbers(steps) => multiples(reach, steps.step, 0.0).collect(),
            Every::Seconds(step) => multiples(reach, step, 0.0).collect(),
            Every::Days(step) => {
                let first = || data.at.first().map_or(0.0, |first| (first / day).floor());
                let rest = if step < DAYS_OF_A_WEEK {
                    first() % step
                } else {
                    f64::from(untrack(locale).first_weekday) - WEEKDAY_OF_DAY_ZERO
                };
                let days = multiples(in_days, step, rest);
                days.map(|at| at * day).collect()
            }
            Every::Months(step) => {
                let months = in_days.map(|end| month_of(day_of(end.floor())));
                let starts = multiples(months, step, 0.0);
                let starts = starts.map(|month| days_of(first_day_of(month)) * day);
                starts.filter(|at| *at >= reach[0]).collect()
            }
        }
    }

    fn written(self, data: &Data, at: f64, is_first: bool, is_long: bool) -> String {
        let day = |at: f64| {
            day_of(at).written(match self.days {
                DayStyle::Weekday => "EEE",
                DayStyle::Initial => "EEEEE",
                DayStyle::Day => "d MMM",
            })
        };
        let month = |at: f64, step: f64| {
            let is_a_year = step % MONTHS_OF_A_YEAR == 0.0 || is_january(at) && !is_first;
            first_day_of(at).written(if is_a_year { "y" } else { "MMM" })
        };
        match (self.every, data.unit) {
            (Every::Numbers(steps), _) => number(at, steps.decimals()),
            (Every::Months(step), unit) => {
                month(month_of(day_of(at / length_of_a_day(unit))), step)
            }
            (Every::Rows(rows), Unit::Months) => month(at, rows * data.band.unwrap_or(1.0)),
            (_, Unit::Names) => {
                let name = data.names.get(at as usize);
                name.map(ToString::to_string).unwrap_or_default()
            }
            (_, Unit::Numbers) => written_plainly(at),
            (_, Unit::Seconds) => {
                let (on, time) = day_and_time(at);
                let is_midnight = (time.hour(), time.minute()) == (0, 0);
                if is_midnight && is_long {
                    day(days_of(on))
                } else {
                    time.written()
                }
            }
            (_, Unit::Days | Unit::Months) => day(at),
        }
    }
}

// Those of years are at each January, if there is one.
fn rows_in(data: &Data, every: f64, reach: [f64; 2]) -> Vec<f64> {
    let (Some(first), Some(band)) = (data.at.first(), data.band) else {
        return Vec::new();
    };
    let is_by_years = data.unit == Unit::Months && (band * every) % MONTHS_OF_A_YEAR == 0.0;
    let mut januaries = data.at.iter().filter(|at| is_by_years && is_january(**at));
    let from = januaries.next().unwrap_or(first);
    let has_label = |at: &f64| ((at - from) / band).round() % every == 0.0;
    let [begin, end] = reach.map(|end| data.at.partition_point(|at| *at < end));
    let rows = data.at[begin..end].iter().copied();
    rows.filter(has_label).collect()
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Date, Moment, Time};

    use super::*;
    use crate::look::Kind;
    use crate::value::Spot;

    fn data(spots: Vec<Spot>, kind: Kind) -> Data {
        let values = vec![1.0; spots.len()];
        Data::new(spots, vec![values], &[kind], false)
    }

    fn days(from: [u16; 3], count: i32) -> Vec<Spot> {
        let [year, month, day] = from;
        let first = Date::new(year.into(), month as u8, day as u8).expect("a day");
        (0..count).map(|by| Spot::Day(first.add_days(by))).collect()
    }

    fn all(data: &Data, most: usize) -> Vec<String> {
        let reach = data.reach();
        let ways = ways(data, reach, most).into_iter();
        let texts = |way: Way| {
            let labels = way.labels(data, reach).into_iter();
            labels.map(|label| label.text).collect::<Vec<_>>().join(" ")
        };
        ways.map(texts).collect()
    }

    #[test]
    fn a_week_has_its_weekdays() {
        let week = days([2026, 3, 2], 7);
        let bars = all(&data(week.clone(), Kind::Bars), 8);
        assert_eq!(
            bars[..3],
            [
                "Mon Tue Wed Thu Fri Sat Sun",
                "M T W T F S S",
                "Mon Wed Fri Sun"
            ]
        );
        assert_eq!(
            all(&data(week, Kind::Line), 8)[0],
            "Mon Tue Wed Thu Fri Sat Sun"
        );
    }

    #[test]
    fn a_day_alone_is_no_weekday() {
        let march = data(days([2026, 3, 1], 1), Kind::Bars);
        assert_eq!(all(&march, 8), ["Mar 1"]);
    }

    #[test]
    fn a_longer_time_has_days_months_and_years() {
        let month = data(days([2026, 3, 1], 31), Kind::Line);
        assert_eq!(
            all(&month, 8)[0],
            "Mar 2 Mar 9 Mar 16 Mar 23 Mar 30",
            "weeks begin on Mondays"
        );
        let year = all(&data(days([2025, 10, 9], 365), Kind::Line), 8);
        assert_eq!(
            year[0], "Nov 2026 Mar May Jul Sep",
            "every two months, as many as fit"
        );
        let ten = all(&data(days([2016, 5, 1], 3_650), Kind::Line), 6);
        assert_eq!(ten[0], "2018 2020 2022 2024 2026");
    }

    #[test]
    fn months_have_their_names_and_the_year_where_it_begins() {
        let month = |count: i32| {
            let first = Date::new(2025, 11, 1).expect("a day");
            let months = (0..count).map(|by| Spot::Day(first.add_months(by)));
            data(months.collect(), Kind::Bars)
        };
        assert_eq!(all(&month(5), 8)[0], "Nov Dec 2026 Feb Mar");
        let long = all(&month(30), 8);
        assert_eq!(
            long,
            ["Nov May Nov May Nov", "2026 2027 2028", "2026 2028", "2026"]
        );
    }

    #[test]
    fn hours_have_the_day_at_midnight_if_there_are_several() {
        let day = Date::new(2026, 3, 9).expect("a day");
        let at = |hour: i32| {
            let time = Time::new((hour % 24) as u8, 0).expect("a time");
            Spot::Moment(Moment::at(day.add_days(hour / 24), time))
        };
        let one = data((0..=24).map(at).collect(), Kind::Line);
        assert_eq!(all(&one, 5)[0], "00:00 06:00 12:00 18:00 00:00");
        let two = data((6..=54).map(at).collect(), Kind::Line);
        assert_eq!(all(&two, 5)[0], "12:00 Tue 12:00 Wed");
    }

    #[test]
    fn numbers_and_names_are_written_as_they_are() {
        let numbers = data(
            (3..=21).map(|at| Spot::Number(at.into())).collect(),
            Kind::Line,
        );
        assert_eq!(all(&numbers, 6)[0], "5 10 15 20");
        let names = ["Food", "Rent", "Fun"].map(|name| Spot::Name(name.into()));
        assert_eq!(
            all(&data(names.to_vec(), Kind::Bars), 4),
            ["Food Rent Fun", "Food Fun", "Food"]
        );
    }
}

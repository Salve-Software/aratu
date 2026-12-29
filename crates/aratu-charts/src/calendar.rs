//! Days, months and moments as numbers that grow with the time, and back.

use aratu_ui::{Date, Moment, Time};

pub(crate) const SECONDS_OF_A_DAY: f64 = 86_400.0;
pub(crate) const DAYS_OF_A_WEEK: f64 = 7.0;
pub(crate) const MONTHS_OF_A_YEAR: f64 = 12.0;
pub(crate) const SHORTEST_MONTH: f64 = 28.0;

// By the clock of the user, on which an hour is missing or twice there on two days of a year.
pub(crate) fn seconds_of(moment: Moment) -> f64 {
    let time = moment.time();
    let seconds = f64::from(time.hour()) * 3_600.0 + f64::from(time.minute()) * 60.0;
    days_of(moment.date()) * SECONDS_OF_A_DAY + seconds
}

pub(crate) fn day_and_time(seconds: f64) -> (Date, Time) {
    let days = (seconds / SECONDS_OF_A_DAY).floor();
    let minutes = ((seconds - days * SECONDS_OF_A_DAY) / 60.0).round() as u32;
    let time = Time::new((minutes / 60).min(23) as u8, (minutes % 60) as u8);
    (day_of(days), time.unwrap_or_default())
}

pub(crate) fn days_of(day: Date) -> f64 {
    day.days_since_epoch().into()
}

pub(crate) fn day_of(days: f64) -> Date {
    Date::from_days_since_epoch(days as i32)
}

pub(crate) fn month_of(day: Date) -> f64 {
    f64::from(day.year()) * MONTHS_OF_A_YEAR + f64::from(day.month()) - 1.0
}

pub(crate) fn first_day_of(month: f64) -> Date {
    let year = (month / MONTHS_OF_A_YEAR).floor();
    let month = month.rem_euclid(MONTHS_OF_A_YEAR);
    let day = Date::new(year as i32, month as u8 + 1, 1);
    day.unwrap_or_else(|| day_of(0.0))
}

pub(crate) fn is_january(month: f64) -> bool {
    month.rem_euclid(MONTHS_OF_A_YEAR) == 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_where_the_clock_shows_it() {
        let day = Date::new(2026, 3, 9).expect("a day");
        let time = Time::new(18, 4).expect("a time");
        let seconds = seconds_of(Moment::at(day, time));
        assert_eq!(day_and_time(seconds), (day, time));
    }

    #[test]
    fn a_month_begins_with_its_first_day() {
        let day = Date::new(2025, 12, 31).expect("a day");
        let december = month_of(day);
        assert_eq!(
            first_day_of(december),
            Date::new(2025, 12, 1).expect("a day")
        );
        assert_eq!([december, december + 1.0].map(is_january), [false, true]);
    }
}

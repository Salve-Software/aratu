//! Days of the calendar, and times of a day.

pub(crate) mod moment;

use std::fmt;
use std::str::FromStr;

use aratu_reactive::is_tracking;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::locale::{LocalTime, local_time, locale};
use crate::today;
use moment::Moment;

const DAYS_PER_ERA: i32 = 146_097;
// From March 1 of the year 0 to January 1 of 1970.
const EPOCH: i32 = 719_468;

/// A day of the Gregorian calendar. Later days are greater. It is kept, written and read as `2026-03-09`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

impl Date {
    /// Returns `None` if there is no such day. Months and days start at 1.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let is_month = (1..=12).contains(&month);
        let is_day = is_month && (1..=days_in_month(year, month)).contains(&day);
        is_day.then_some(Self { year, month, day })
    }

    /// Returns the day on the clock of the user. Reactive: what reads it follows when another day begins, at
    /// midnight, while nobody used the app, or as the clock or the time zone of the phone is set.
    pub fn today() -> Self {
        if is_tracking() {
            today::follow();
        }
        local_time().into()
    }

    pub fn year(self) -> i32 {
        self.year
    }

    /// Returns the month, from 1 to 12.
    pub fn month(self) -> u8 {
        self.month
    }

    /// Returns the day of the month, from 1.
    pub fn day(self) -> u8 {
        self.day
    }

    /// Returns the days since 1970-01-01.
    pub fn days_since_epoch(self) -> i32 {
        let year = self.year - i32::from(self.month <= 2);
        let (era, year_of_era) = (year.div_euclid(400), year.rem_euclid(400));
        let month_from_march = (i32::from(self.month) + 9) % 12;
        let day_of_year = (153 * month_from_march + 2) / 5 + i32::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * DAYS_PER_ERA + day_of_era - EPOCH
    }

    pub fn from_days_since_epoch(days: i32) -> Self {
        let days = days + EPOCH;
        let (era, day_of_era) = (days.div_euclid(DAYS_PER_ERA), days.rem_euclid(DAYS_PER_ERA));
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_from_march = (5 * day_of_year + 2) / 153;
        let month = ((month_from_march + 2) % 12 + 1) as u8;
        Self {
            year: era * 400 + year_of_era + i32::from(month <= 2),
            month,
            day: (day_of_year - (153 * month_from_march + 2) / 5 + 1) as u8,
        }
    }

    /// Returns the day of the week, from 0 for Monday.
    pub fn weekday(self) -> u8 {
        (self.days_since_epoch() + 3).rem_euclid(7) as u8
    }

    pub fn add_days(self, days: i32) -> Self {
        Self::from_days_since_epoch(self.days_since_epoch() + days)
    }

    /// Returns the same day of another month, or the last one of a month that is shorter.
    pub fn add_months(self, months: i32) -> Self {
        let first = month_at(self.month_index() + months);
        Self {
            day: self.day.min(days_in_month(first.year, first.month)),
            ..first
        }
    }

    /// Returns the first day of its month, as for a sum of each month.
    pub fn start_of_month(self) -> Self {
        Self { day: 1, ..self }
    }

    /// Returns the first day of its week, which is the one with which the calendar of the user begins.
    pub fn start_of_week(self) -> Self {
        let first = locale().first_weekday;
        let since = (self.weekday() + 7 - first % 7) % 7;
        self.add_days(-i32::from(since))
    }

    fn month_index(self) -> i32 {
        self.year * 12 + i32::from(self.month) - 1
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// A time of the day, from 00:00 to 23:59. It is kept, written and read as `07:30`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    hour: u8,
    minute: u8,
}

impl Time {
    /// Returns `None` past 23:59.
    pub const fn new(hour: u8, minute: u8) -> Option<Self> {
        if hour < 24 && minute < 60 {
            Some(Self { hour, minute })
        } else {
            None
        }
    }

    /// Returns the time on the clock of the user.
    pub fn now() -> Self {
        local_time().into()
    }

    pub fn hour(self) -> u8 {
        self.hour
    }

    pub fn minute(self) -> u8 {
        self.minute
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

impl From<LocalTime> for Date {
    fn from(
        LocalTime {
            year, month, day, ..
        }: LocalTime,
    ) -> Self {
        Self { year, month, day }
    }
}

impl From<LocalTime> for Time {
    fn from(LocalTime { hour, minute, .. }: LocalTime) -> Self {
        Self { hour, minute }
    }
}

/// Why a text is no `Date`, no `Time` or no `Moment`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateError(&'static str);

impl fmt::Display for DateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for DateError {}

impl FromStr for Date {
    type Err = DateError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut parts = text.rsplitn(3, '-');
        let [day, month, year] = [(); 3].map(|()| parts.next().unwrap_or_default());
        let day = (year
            .parse()
            .ok()
            .zip(month.parse().ok())
            .zip(day.parse().ok()))
        .and_then(|((year, month), day)| Self::new(year, month, day));
        day.ok_or(DateError("a day is written as 2026-03-09"))
    }
}

impl FromStr for Time {
    type Err = DateError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (hour, minute) = text.split_once(':').unwrap_or_default();
        let time = (hour.parse().ok().zip(minute.parse().ok()))
            .and_then(|(hour, minute)| Self::new(hour, minute));
        time.ok_or(DateError("a time is written as 07:30"))
    }
}

macro_rules! kept_as_text {
    ($($kind:ty),*) => {
        $(impl Serialize for $kind {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $kind {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = std::borrow::Cow::<'_, str>::deserialize(deserializer)?;
                text.parse().map_err(D::Error::custom)
            }
        })*
    };
}

kept_as_text!(Date, Time, Moment);

fn month_at(index: i32) -> Date {
    Date {
        year: index.div_euclid(12),
        month: index.rem_euclid(12) as u8 + 1,
        day: 1,
    }
}

fn days_in_month(year: i32, month: u8) -> u8 {
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).expect("a day of the calendar")
    }

    fn time(hour: u8, minute: u8) -> Time {
        Time::new(hour, minute).expect("a time of the day")
    }

    #[test]
    fn days_that_do_not_exist_are_refused() {
        let missing = [
            (2025, 2, 29),
            (1900, 2, 29),
            (2026, 4, 31),
            (2026, 13, 1),
            (2026, 0, 1),
            (2026, 1, 0),
        ];
        for (year, month, day) in missing {
            assert_eq!(Date::new(year, month, day), None, "{year}-{month}-{day}");
        }
        assert!(Date::new(2000, 2, 29).is_some() && Date::new(2024, 2, 29).is_some());
    }

    #[test]
    fn every_day_of_eight_centuries_follows_the_one_before() {
        let mut expected = date(1_600, 1, 1);
        let mut weekday = 5;
        for days in expected.days_since_epoch()..=date(2_400, 12, 31).days_since_epoch() {
            let found = Date::from_days_since_epoch(days);
            assert_eq!((found, found.weekday()), (expected, weekday));
            assert_eq!(found.days_since_epoch(), days);
            let is_last = found.day == days_in_month(found.year, found.month);
            expected = match (is_last, found.month) {
                (true, 12) => date(found.year + 1, 1, 1),
                (true, month) => date(found.year, month + 1, 1),
                (false, month) => date(found.year, month, found.day + 1),
            };
            weekday = (weekday + 1) % 7;
        }
    }

    #[test]
    fn a_month_away_is_the_same_day_or_the_last_one() {
        assert_eq!(date(2026, 1, 31).add_months(1), date(2026, 2, 28));
        assert_eq!(date(2024, 1, 31).add_months(1), date(2024, 2, 29));
        assert_eq!(date(2026, 1, 15).add_months(-13), date(2024, 12, 15));
        assert_eq!(date(2026, 3, 31).start_of_month(), date(2026, 3, 1));
        assert_eq!(date(2026, 12, 31).add_days(1), date(2027, 1, 1));
        assert_eq!(date(1970, 1, 1).days_since_epoch(), 0);
        assert_eq!(date(1970, 1, 1).weekday(), 3, "a Thursday");
    }

    #[test]
    fn dates_are_written_in_the_order_they_sort() {
        assert_eq!(date(2026, 3, 9).to_string(), "2026-03-09");
        assert!(date(2026, 3, 9) < date(2026, 11, 1));
    }

    #[test]
    fn a_day_and_a_time_are_kept_as_text() {
        let days = HashMap::from([(date(2026, 3, 9), vec![time(7, 5), time(22, 0)])]);
        let kept = serde_json::to_string(&days).expect("they are texts");
        assert_eq!(kept, r#"{"2026-03-09":["07:05","22:00"]}"#);
        let read: HashMap<Date, Vec<Time>> = serde_json::from_str(&kept).expect("as it was");
        assert_eq!(read, days);
        assert_eq!("-0044-03-15".parse(), Ok(date(-44, 3, 15)));
        for wrong in ["", "2026-02-30", "2026-3", "09/03/2026", "tomorrow"] {
            assert!(wrong.parse::<Date>().is_err(), "{wrong}");
            assert!(serde_json::from_value::<Date>(wrong.into()).is_err());
        }
        for wrong in ["", "7", "24:00", "07:60", "7h30"] {
            assert!(wrong.parse::<Time>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn times_past_the_day_are_refused() {
        assert_eq!(Time::new(24, 0), None);
        assert_eq!(Time::new(3, 60), None);
        assert_eq!(time(7, 5).to_string(), "07:05");
        assert!(time(9, 59) < time(10, 0));
    }
}

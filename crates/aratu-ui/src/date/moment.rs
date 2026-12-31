//! Moments, as servers tell them, and what the clock of the user shows then.

use std::fmt;
use std::ops::{Add, Sub};
use std::str::FromStr;
use std::time::Duration;

use aratu_reactive::is_tracking;

use super::{Date, DateError, Time};
use crate::locale::{unix_millis, utc_offset_at};
use crate::place;

const SECOND: i64 = 1_000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// A moment, as servers tell it: it is read from `2026-03-09T18:04:00Z`, and kept and sent as such a text.
/// Later ones are greater, and `later - earlier` is a `Duration`, as of an `Instant`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment {
    millis: i64,
}

impl Moment {
    /// Returns the moment that it is now. In a test it goes on with `advance`, and `background` has the
    /// one in which it was begun.
    pub fn now() -> Self {
        Self {
            millis: unix_millis(),
        }
    }

    /// Returns when the clock of the user shows this time on this day, to send it to a server.
    pub fn at(day: Date, time: Time) -> Self {
        let shown = millis_in_utc(day, time);
        let nearly = shown - offset_at(shown);
        Self {
            millis: shown - offset_at(nearly),
        }
    }

    /// Returns the day on the calendar of the user. Reactive, as `time` is: a phone may go on a journey.
    pub fn date(self) -> Date {
        day_of(self.shown())
    }

    /// Returns the time on the clock of the user.
    pub fn time(self) -> Time {
        time_of(self.shown())
    }

    /// Returns how long ago it was, which is nothing for one that is to come.
    pub fn elapsed(self) -> Duration {
        Self::now() - self
    }

    /// For a server that counts the seconds since 1970.
    pub fn from_unix_seconds(seconds: i64) -> Self {
        Self::from_unix_millis(seconds.saturating_mul(SECOND))
    }

    /// For a server that counts milliseconds, as JavaScript does.
    pub fn from_unix_millis(millis: i64) -> Self {
        Self { millis }
    }

    pub fn unix_seconds(self) -> i64 {
        self.millis.div_euclid(SECOND)
    }

    pub fn unix_millis(self) -> i64 {
        self.millis
    }

    fn shown(self) -> i64 {
        if is_tracking() {
            place::follow();
        }
        self.millis + offset_at(self.millis)
    }
}

impl Sub for Moment {
    type Output = Duration;

    fn sub(self, earlier: Self) -> Duration {
        let millis = self.millis.saturating_sub(earlier.millis);
        Duration::from_millis(u64::try_from(millis).unwrap_or(0))
    }
}

impl Add<Duration> for Moment {
    type Output = Self;

    fn add(self, time: Duration) -> Self {
        Self::from_unix_millis(self.millis.saturating_add(millis_of(time)))
    }
}

impl Sub<Duration> for Moment {
    type Output = Self;

    fn sub(self, time: Duration) -> Self {
        Self::from_unix_millis(self.millis.saturating_sub(millis_of(time)))
    }
}

fn millis_of(time: Duration) -> i64 {
    i64::try_from(time.as_millis()).unwrap_or(i64::MAX)
}

fn offset_at(millis: i64) -> i64 {
    i64::from(utc_offset_at(millis.div_euclid(SECOND))) * SECOND
}

fn millis_in_utc(day: Date, time: Time) -> i64 {
    let hours = i64::from(day.days_since_epoch()) * DAY + i64::from(time.hour()) * HOUR;
    hours + i64::from(time.minute()) * MINUTE
}

fn day_of(millis: i64) -> Date {
    Date::from_days_since_epoch(millis.div_euclid(DAY) as i32)
}

fn time_of(millis: i64) -> Time {
    let millis = millis.rem_euclid(DAY);
    Time {
        hour: (millis / HOUR) as u8,
        minute: (millis % HOUR / MINUTE) as u8,
    }
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (day, time) = (day_of(self.millis), time_of(self.millis));
        let millis = self.millis.rem_euclid(MINUTE);
        let (seconds, millis) = (millis / SECOND, millis % SECOND);
        write!(f, "{day}T{time}:{seconds:02}.{millis:03}Z")
    }
}

impl FromStr for Moment {
    type Err = DateError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        read(text).ok_or(DateError("a moment is written as 2026-03-09T18:04:00Z"))
    }
}

// The seconds, their parts and the place on Earth may be missing. Without a place it is UTC.
fn read(text: &str) -> Option<Moment> {
    let (day, rest) = text.split_at_checked(10)?;
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let place = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (clock, place) = rest.split_at(place);
    let (clock, parts) = clock.split_once('.').unwrap_or((clock, ""));
    let (time, seconds) = clock.split_at_checked(5)?;
    let seconds = seconds.strip_prefix(':').unwrap_or("0");
    let seconds: u8 = seconds.parse().ok().filter(|seconds| *seconds <= 60)?;
    let shown = millis_in_utc(day.parse().ok()?, time.parse().ok()?);
    let millis = shown + i64::from(seconds) * SECOND + millis_in(parts)?;
    Some(Moment {
        millis: millis - offset_in(place)?,
    })
}

fn millis_in(parts: &str) -> Option<i64> {
    let digits = parts.bytes().chain(*b"000").take(3);
    digits.into_iter().try_fold(0, |millis, digit| {
        digit
            .is_ascii_digit()
            .then(|| millis * 10 + i64::from(digit - b'0'))
    })
}

fn offset_in(place: &str) -> Option<i64> {
    let sign = match place.bytes().next() {
        None | Some(b'Z' | b'z') => return (place.len() < 2).then_some(0),
        Some(b'-') => -1,
        Some(_) => 1,
    };
    let clock: String = place[1..].chars().filter(|letter| *letter != ':').collect();
    let (hours, minutes) = clock.split_at_checked(2)?;
    let minutes = if minutes.is_empty() { "0" } else { minutes };
    let away = Time::new(hours.parse().ok()?, minutes.parse().ok()?)?;
    Some(sign * (i64::from(away.hour) * HOUR + i64::from(away.minute) * MINUTE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Headless, column, text};

    fn moment(text: &str) -> Moment {
        text.parse().expect(text)
    }

    #[test]
    fn a_moment_is_read_in_each_way_that_servers_write_it() {
        let same = moment("2026-12-26T18:04:00Z");
        for text in [
            "2026-12-26T18:04:00.000Z",
            "2026-12-26T18:04:00.000000000Z",
            "2026-12-26t18:04z",
            "2026-12-26T18:04:00",
            "2026-12-26 18:04:00",
            "2026-12-26T15:04:00-03:00",
            "2026-12-26T23:34:00+0530",
            "2026-12-27T03:04:00+09",
        ] {
            assert_eq!(moment(text), same, "{text}");
        }
        assert_eq!(moment("2026-12-26T18:04:00.25Z").unix_millis() % 1_000, 250);
        assert_eq!(same.unix_seconds(), 1_798_308_240);
        assert_eq!(Moment::from_unix_seconds(1_798_308_240), same);
        for wrong in [
            "",
            "2026-12-26",
            "2026-12-26T",
            "2026-12-26T25:04:00Z",
            "2026-12-26T18:04:61Z",
            "2026-12-26T18:04:00.xZ",
            "2026-12-26T18:04:00Zz",
            "2026-12-26T18:04:00+99:00",
            "2026-02-30T18:04:00Z",
            "yesterday",
            "2026-12-2é",
        ] {
            assert!(wrong.parse::<Moment>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn moments_are_written_in_the_order_they_sort() {
        let texts = [
            "1969-12-31T23:59:59.999Z",
            "1970-01-01T00:00:00.000Z",
            "2026-12-26T18:04:00.000Z",
            "2026-12-26T18:04:00.250Z",
            "2026-12-26T18:04:01.000Z",
        ];
        assert_eq!(texts.map(|text| moment(text).to_string()), texts);
        assert!(texts.is_sorted_by_key(|text| moment(text)));
        let kept = serde_json::to_string(&moment(texts[2])).expect("a text");
        assert_eq!(kept, "\"2026-12-26T18:04:00.000Z\"");
        assert_eq!(
            serde_json::from_str::<Moment>(&kept).ok(),
            Some(moment(texts[2]))
        );
    }

    #[test]
    fn a_moment_has_the_day_and_the_time_of_where_the_user_is() {
        let mut app = Headless::new(100.0, 100.0, 1.0, column);
        let sent = moment("2026-03-10T01:30:00Z");
        let shown = || (sent.date().to_string(), sent.time().to_string());
        assert_eq!(shown(), ("2026-03-10".into(), "01:30".into()));
        app.set_time_zone("America/Sao_Paulo", -3.0);
        assert_eq!(
            shown(),
            ("2026-03-09".into(), "22:30".into()),
            "in São Paulo"
        );
        assert_eq!(Moment::at(sent.date(), sent.time()), sent);
        app.set_time_zone("Asia/Kolkata", 5.5);
        assert_eq!(shown(), ("2026-03-10".into(), "07:00".into()), "in Mumbai");
        assert_eq!(Moment::at(sent.date(), sent.time()), sent);
    }

    #[test]
    fn it_is_the_same_moment_on_a_journey_and_the_clock_goes_on() {
        let mut app = Headless::new(100.0, 100.0, 1.0, column);
        let begin = Moment::now();
        assert_eq!(begin.to_string(), "2026-01-15T10:00:00.000Z");
        app.set_time_zone("America/Sao_Paulo", -3.0);
        assert_eq!((Moment::now(), Time::now()), (begin, begin.time()));
        assert_eq!(Time::now().to_string(), "07:00");
        app.advance(90.5);
        assert_eq!(begin.elapsed(), Duration::from_millis(90_500));
        assert_eq!(Moment::now() - Duration::from_millis(90_500), begin);
        assert_eq!(begin + begin.elapsed(), Moment::now());
        assert_eq!(begin - Moment::now(), Duration::ZERO, "it is over");
        let time = Time::new(22, 0).expect("a time of the day");
        app.set_local_time(Date::today(), time);
        assert_eq!(Moment::now().to_string(), "2026-01-16T01:00:00.000Z");
    }

    #[test]
    fn what_shows_a_moment_follows_the_phone_to_another_place() {
        let sent = moment("2026-03-10T01:30:00Z");
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            column().child(text(move || sent.time().to_string()))
        });
        assert_eq!(app.read(), ["01:30"]);
        app.set_time_zone("America/Sao_Paulo", -3.0);
        assert_eq!(app.read(), ["22:30"]);
    }

    #[test]
    #[cfg(unix)]
    fn the_clock_of_the_system_and_its_place_agree() {
        let now = Moment::now();
        let clock = crate::local_time();
        assert_eq!(now.date(), clock.into());
        let minutes = |time: Time| i32::from(time.hour()) * 60 + i32::from(time.minute());
        assert!(
            minutes(clock.into()) - minutes(now.time()) <= 1,
            "{clock:?}"
        );
    }
}

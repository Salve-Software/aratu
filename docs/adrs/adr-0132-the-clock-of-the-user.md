# ADR-0132: Days and reminders follow the clock of the user

**Status:** Accepted
**Date:** 2026-12-27, amended 2026-12-31
**Version:** 1.4

---

## Context

Habits, medicine, a diary, what is due today: many apps turn around the day. Aratu had a part of what they need:

- `Date` was a type of the components, for the calendar. It could not be kept: no JSON, no column.
- The day was read once. An app that stays open over midnight, as on a tablet or a desktop, went on
  with yesterday, and so did one that a phone had only put to sleep.
- In a test it was always 2026-01-15, 10:00, so nobody could see what an app shows on the next day.
- A notification was shown now or after a duration. For 7:30 tomorrow an app had to count seconds,
  which is an hour off when the clocks change, and wrong after a journey. None came back each week.
- A server says when a message was sent as `2026-03-09T18:04:00Z`, and nothing told an app what the
  clock of its user showed then.
- A server that writes to its users at seven in the morning has to know where each of them is.

## Decision

**`Date` and `Time` are what a calendar and a clock show**, with no time zone, in the core. They are
kept as text, `2026-03-09` and `07:30`: in JSON, as the key of a map, and in a column, where they
sort.

**`Date::today()` is read as a signal is.** It returns what the clock shows, always. What reads it
in a closure, a memo or an effect runs again when another day has begun. Three things tell: a timer
at midnight, the return of the app to the front, and any other call of the app, such as a touch. The
timer is there only once something has read the day so, and an app that never does pays for one look
at a thread's `Cell` in each call.

**The clock of a test goes on** with `advance`, and `Headless::set_local_time` changes it. It begins
where it always stood.

**A `Moment` is what a server tells** (version 1.1): milliseconds since 1970, read from each way in
which servers write it, and written in the one that JavaScript has, `2026-03-09T18:04:00.000Z`,
which also sorts as a text. `date` and `time` ask the C library of the system how far the clocks of
the user were from UTC at that moment, so summer and winter are right. They are read as a signal is,
and run again if the phone comes back to the front in another place.

**The time zone has a name** (version 1.2): `time_zone()` is `America/Sao_Paulo`, as the table that all systems
share has it, for a server and for a crate that knows its rules. It is found where the C library finds the
zone of `date` and `time`, so that they agree: in a property of the system on Android, and in the link
`/etc/localtime` on Linux. On an iPhone Foundation tells it. That takes 0.12 ms on an Apple M4, so it is asked
again only if the clocks are others by then, or if the app comes back to the front. What reads it follows,
as with a moment. A test has no table of zones, and says both: `set_time_zone("America/Sao_Paulo", -3.0)`.

**A clock that is set under an open app is told by the system** (version 1.3), as after a flight, when the
network gives the phone the time of the place. The timer had counted to the midnight of the clock before, so the
screen was that of yesterday until somebody touched it, and that touch went to what was replaced. Android says
`ACTION_TIME_CHANGED` and `ACTION_TIMEZONE_CHANGED`, Apple's systems `NSSystemClockDidChange` and
`NSSystemTimeZoneDidChange`. They are asked for once something reads the day or the zone so, and on a thread of
the pool: Android took 0.2 to 6 ms to register as an app opened on an emulator, of which its thread pays 35 µs
now. Linux and Windows tell nothing, and there the next touch does.

**What a calendar allows goes on with the clock too** (version 1.4). Its `range` took two days, and the samples
gave it `..=Date::today()`: in an app that was left open over night the calendar had no new day, and its docs said
to make another one. It takes a closure now, as all that may change does. Who looks at the last month, which is
this one, goes on to the next with it.

**A reminder is a day and a time, or days of the week and a time**, and not a moment: `show_at(day,
time)` and `show_every(weekdays, time)`. The system of an iPhone takes them as they are, as one
request for each weekday, or one for all seven. Android has only alarms at a moment. So the rule is
kept beside the notification, in Java, as the alarm wakes a process that never loads the library.
The next moment is worked out when an alarm goes off, after a restart, and when the time zone or the
clock was changed.

What has passed is not shown, on any system, and `show_at` says so. `show_every` with no days
cancels the reminder: that is what a form with no day chosen means.

## Alternatives Considered

- **`chrono`, `jiff` or `time` for dates.** They have durations, zones and formats, and are well
  known. What an app says about its days needs none of it, and the systems have the zones
  already. An app that needs more takes the crate, beside the six numbers of `LocalTime`.
- **`SystemTime` for what a server tells.** It has no text, no day and no place.
- **The crate `iana-time-zone` for the name.** It asks each system the same. It comes with bindings of its own
  to the systems, beside those that Aratu has, for a function of some lines on each.
- **A signal `today()` beside `Date::today()`.** Then the shorter way is the one that goes wrong at
  midnight.
- **The notices of the systems at midnight** (`NSCalendarDayChanged`, `ACTION_DATE_CHANGED`) in place of the
  timer. There are none on Linux and Windows, and a test would still need its own way.
- **Many reminders set ahead, each once.** An iPhone keeps 64, and the user has to open the app
  before they run out.
- **The rule worked out in Rust, on Android too.** The receiver would load the library, 4 MB, to
  add a day.

## Consequences

- **A moment without a place on Earth is taken for UTC**, as databases write it. One that a server
  means in its own time is wrong by that.
- **On Windows the zone is `UTC`**, as its clock is told there.
- **An app that is left open can be an hour late**, on the two nights in which the clocks change:
  the timer counts 24 hours. The next touch puts it right.
- **An iPhone keeps 64 reminders of an app**, and a habit on five weekdays takes five.
- **Android is some minutes late**, as it was: exact alarms need `USE_EXACT_ALARM`, which its store
  gives to alarms and calendars. An app that has it is on time, and one on Android 11 is too.
- A reminder does not know what happened in the app. That a habit is done already today is not a
  reason to stay silent, unless the app asks for it again.
- **Seen on no phone yet.** Both sides are compiled for them. The rule of Android is tested on the
  machine that builds (`scripts/check_java.sh`), with the clocks of São Paulo and Berlin, and the
  requests of iOS are not tested.

## Prior Art

- [`Temporal.PlainDate`](https://tc39.es/proposal-temporal/docs/plaindate.html) in JavaScript, and
  [`LocalDate`](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/time/LocalDate.html)
  in Java: a day with no time zone.
- [`Temporal.Now.timeZoneId`](https://tc39.es/proposal-temporal/docs/now.html): the zone of the system as a
  name, which is a text.
- [`iana-time-zone`](https://docs.rs/iana-time-zone/latest/iana_time_zone/), for where each system has it, and
  [`resetSystemTimeZone`](https://developer.apple.com/documentation/foundation/nstimezone/resetsystemtimezone())
  of Foundation, without which an app has the zone that it opened in.
- [Theory and pragmatics of the tz code and data](https://data.iana.org/time-zones/theory.html), for what the
  names are made of.
- [`Intent.ACTION_TIME_CHANGED`](https://developer.android.com/reference/android/content/Intent#ACTION_TIME_CHANGED)
  of Android, and `NSSystemClockDidChange` of
  [Foundation](https://developer.apple.com/documentation/foundation/nsnotification/name-swift.struct/nssystemclockdidchange),
  for a clock that is set.

## References

- [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md),
  [ADR-0121](adr-0121-a-test-does-what-a-person-can.md)
- `crates/aratu-ui/src/{date,today,locale,place,clocks}.rs`, `crates/aratu-notifications`

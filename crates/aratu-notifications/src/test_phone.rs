//! The notifications of a test, which are noted in place of shown.

use std::time::{Duration, Instant};

use aratu_ui::{Date, Time, local_time, now, on_test_phone, untrack};

use crate::{Notification, Permission, When, permission};

const DAY_SECONDS: i64 = 86_400;

/// A notification of a headless app. It still `waits` this long to be shown, which is zero once it is. One
/// that comes back does so on its `weekdays`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notified {
    pub id: String,
    pub title: String,
    pub body: String,
    pub link: Option<String>,
    pub waits: Duration,
    pub weekdays: Vec<u8>,
}

#[derive(Default)]
struct Asked(Vec<(Notification, When, Instant)>);

#[derive(Default)]
struct Badge(u32);

fn seconds_on_the_clock(day: Date, time: Time) -> i64 {
    let minutes = i64::from(time.hour()) * 60 + i64::from(time.minute());
    i64::from(day.days_since_epoch()) * DAY_SECONDS + minutes * 60
}

fn time_until(when: &When, asked: Instant) -> Duration {
    let (today, clock) = (Date::from(local_time()), local_time());
    let now_on_clock = seconds_on_the_clock(today, clock.into()) + i64::from(clock.second);
    let until = |day: Date, time: Time| seconds_on_the_clock(day, time) - now_on_clock;
    let seconds = match when {
        When::After(delay) => return (asked + *delay).saturating_duration_since(now()),
        When::At(day, time) => until(*day, *time),
        When::Every(weekdays, time) => {
            let days = (0..=7).map(|days| today.add_days(days));
            let mut asked_for = days.filter(|day| weekdays.contains(&day.weekday()));
            let next = asked_for.find_map(|day| Some(until(day, *time)).filter(|left| *left > 0));
            next.unwrap_or_default()
        }
    };
    Duration::from_secs(u64::try_from(seconds).unwrap_or_default())
}

/// Returns the notifications of a headless app, shown or waiting for their time, for tests. As on a phone
/// there are none without the permission: the app requests it, and `answer_requests_with` answers.
pub fn notified() -> Vec<Notified> {
    let of = |(notification, when, asked): &(Notification, When, Instant)| {
        let Notification {
            id,
            title,
            body,
            link,
        } = notification.clone();
        Notified {
            id,
            title,
            body,
            link,
            waits: time_until(when, *asked),
            weekdays: match when {
                When::Every(weekdays, _) => weekdays.clone(),
                When::After(_) | When::At(..) => Vec::new(),
            },
        }
    };
    on_test_phone(|Asked(asked)| asked.iter().map(of).collect())
}

pub(crate) fn show(notification: Notification, when: When) {
    if untrack(permission) != Permission::Granted {
        return eprintln!(
            "nobody sees the notification {:?}: its user did not allow them. `request_permission` \
             asks, and `answer_requests_with` answers in a test",
            notification.title
        );
    }
    cancel(&notification.id);
    on_test_phone(|Asked(asked)| asked.push((notification, when, now())));
}

pub(crate) fn cancel(id: &str) {
    on_test_phone(|Asked(asked)| asked.retain(|(notification, ..)| notification.id != id));
}

// One that comes back each week is shown and waits, and only this one is removed.
pub(crate) fn dismiss_all() {
    let still_comes = |when: &When, asked| !time_until(when, asked).is_zero();
    on_test_phone(|Asked(asked)| asked.retain(|(_, when, at)| still_comes(when, *at)));
}

pub(crate) fn set_badge(count: u32) {
    on_test_phone(|badge: &mut Badge| badge.0 = count);
}

/// Returns the number on the icon of a headless app, for tests.
pub fn badge() -> u32 {
    on_test_phone(|badge: &mut Badge| badge.0)
}

#[cfg(test)]
mod tests {
    use aratu_system::answer_requests_with;
    use aratu_ui::{Config, Headless, spawn, text};

    use super::*;
    use crate::request_permission;

    fn open() -> Headless {
        Headless::launch(|| {
            aratu_ui::run(Config::default(), || {
                let remind = || {
                    let tide = Notification::new("High tide").id("tide").link("app://tide");
                    tide.show_after(Duration::from_mins(1));
                };
                let remind = move || {
                    spawn(async move {
                        request_permission().await;
                        remind();
                    })
                };
                text("Remind me").padding(80.0).on_tap(remind)
            })
        })
    }

    #[test]
    fn a_notification_waits_for_its_time_and_is_shown() {
        answer_requests_with(Permission::Granted);
        let mut app = open();
        app.tap("Remind me");
        app.settle();
        let one = |waits| Notified {
            id: "tide".into(),
            title: "High tide".into(),
            body: String::new(),
            link: Some("app://tide".into()),
            waits,
            weekdays: Vec::new(),
        };
        let [Notified { waits, .. }] = &notified()[..] else {
            panic!("one notification: {:?}", notified());
        };
        assert!(*waits > Duration::from_secs(59), "{waits:?}");
        app.advance(61.0);
        assert_eq!(notified(), [one(Duration::ZERO)]);
        app.tap("Remind me");
        app.settle();
        assert_eq!(notified().len(), 1, "the same `id` takes its place");
        crate::cancel("tide");
        assert_eq!(notified(), []);
    }

    fn app_with(remind: impl Fn() + 'static) -> Headless {
        answer_requests_with(Permission::Granted);
        let mut app = Headless::launch(|| {
            aratu_ui::run(Config::default(), move || {
                spawn(async move {
                    request_permission().await;
                    remind();
                });
                text("Reminders")
            })
        });
        app.settle();
        app
    }

    fn time(hour: u8, minute: u8) -> Time {
        Time::new(hour, minute).expect("a time of the day")
    }

    fn waits() -> Vec<(String, f32)> {
        let hours = |waits: Duration| waits.as_secs_f32() / 3_600.0;
        let notified = notified().into_iter();
        notified.map(|one| (one.id, hours(one.waits))).collect()
    }

    #[test]
    fn a_reminder_follows_the_clock_of_its_user() {
        let today = Date::new(2026, 1, 15).expect("a Thursday");
        let mut app = app_with(move || {
            let remind = |id: &str| Notification::new("High tide").id(id);
            remind("noon").show_at(today, time(12, 0));
            remind("gone").show_at(today, time(10, 0));
            remind("each day").show_every(0..7, time(7, 30));
            remind("weekend").show_every([6, 5, 5, 9], time(9, 0));
            remind("never").show_every([], time(9, 0));
        });
        let now = |waits: &[(&str, f32)]| -> Vec<(String, f32)> {
            waits
                .iter()
                .map(|(id, hours)| ((*id).to_owned(), *hours))
                .collect()
        };
        assert_eq!(
            waits(),
            now(&[("noon", 2.0), ("each day", 21.5), ("weekend", 47.0)])
        );
        assert_eq!(notified()[2].weekdays, [5, 6]);

        app.set_local_time(today.add_days(2), time(9, 0));
        assert_eq!(
            waits(),
            now(&[("noon", 0.0), ("each day", 22.5), ("weekend", 24.0)])
        );

        Notification::new("Low tide")
            .id("weekend")
            .show_at(today.add_days(3), time(9, 0));
        assert_eq!(
            waits()[2],
            ("weekend".to_owned(), 24.0),
            "it takes the place of the other"
        );
        Notification::new("Low tide")
            .id("each day")
            .show_every([], time(9, 0));
        assert_eq!(
            waits().len(),
            2,
            "a reminder with no days left is cancelled"
        );
    }

    #[test]
    fn nobody_sees_a_notification_that_is_not_allowed() {
        let mut app = open();
        app.tap("Remind me");
        app.settle();
        assert_eq!(notified(), []);
    }

    #[test]
    fn another_phone_has_no_notifications() {
        answer_requests_with(Permission::Granted);
        let mut app = open();
        app.tap("Remind me");
        app.settle();
        app.relaunch(|| aratu_ui::run(Config::default(), || text("Open again")));
        assert_eq!(notified().len(), 1);
        let _other = open();
        assert_eq!(notified(), []);
        assert_eq!(permission(), Permission::Undecided);
    }
}

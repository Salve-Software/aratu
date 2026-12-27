//! The notifications of a test, which are noted in place of shown.

use std::time::{Duration, Instant};

use aratu_ui::{now, on_test_phone, untrack};

use crate::{Notification, Permission, permission};

/// A notification of a headless app. It still `waits` this long to be shown, which is zero once it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notified {
    pub id: String,
    pub title: String,
    pub body: String,
    pub link: Option<String>,
    pub waits: Duration,
}

#[derive(Default)]
struct Asked(Vec<(Notification, Instant)>);

/// Returns the notifications of a headless app, shown or waiting for their time, for tests. As on a phone
/// there are none without the permission: the app requests it, and `answer_requests_with` answers.
pub fn notified() -> Vec<Notified> {
    let now = now();
    let of = |(notification, due): &(Notification, Instant)| {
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
            waits: due.saturating_duration_since(now),
        }
    };
    on_test_phone(|Asked(asked)| asked.iter().map(of).collect())
}

pub(crate) fn show(notification: Notification, delay: Duration) {
    if untrack(permission) != Permission::Granted {
        return eprintln!(
            "nobody sees the notification {:?}: its user did not allow them. `request_permission` \
             asks, and `answer_requests_with` answers in a test",
            notification.title
        );
    }
    let due = now() + delay;
    cancel(&notification.id);
    on_test_phone(|Asked(asked)| asked.push((notification, due)));
}

pub(crate) fn cancel(id: &str) {
    on_test_phone(|Asked(asked)| asked.retain(|(notification, _)| notification.id != id));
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

//! Notifications that the app shows on its device, now or later. Linux and Windows show none.
#![cfg_attr(
    target_vendor = "apple",
    expect(unsafe_code, reason = "UserNotifications is Objective-C")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod desktop;
mod test_phone;

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use aratu_system::Permission;
use aratu_system::ServicePermission;
use aratu_ui::Headless;

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use desktop as platform;
pub use test_phone::{Notified, notified};

/// A notification that is being described. Nothing happens until one of the `show` methods.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct Notification {
    id: String,
    title: String,
    body: String,
    link: Option<String>,
}

impl Notification {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            id: unique_id(),
            title: title.into(),
            body: String::new(),
            link: None,
        }
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into();
        self
    }

    /// Opens the app with this link when the notification is tapped. `on_link` gets it.
    pub fn link(mut self, link: impl Into<String>) -> Self {
        self.link = Some(link.into());
        self
    }

    /// Identifies the notification for `cancel`. It replaces another one with the same `id`.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = id.into();
        self
    }

    /// Shows the notification now, also when the app is open.
    pub fn show(self) {
        self.show_after(Duration::ZERO);
    }

    /// Shows the notification after a delay, even if the app is closed by then. Android can take
    /// some minutes more.
    pub fn show_after(self, delay: Duration) {
        if Headless::is_running() {
            test_phone::show(self, delay);
        } else {
            platform::show(self, delay);
        }
    }
}

fn unique_id() -> String {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    let number = LAST.fetch_add(1, Ordering::Relaxed);
    format!("{}-{number}", time.unwrap_or_default().as_millis())
}

thread_local! {
    static PERMISSION: ServicePermission =
        const { ServicePermission::new(platform::permission, platform::request_permission) };
}

/// Returns whether the user lets the app show notifications. Reactive: it follows the settings.
pub fn permission() -> Permission {
    PERMISSION.with(ServicePermission::get)
}

/// Asks the user to allow notifications, if that is undecided.
pub async fn request_permission() -> Permission {
    aratu_system::request_permission(&PERMISSION).await
}

/// Removes a notification, shown or waiting for its time.
pub fn cancel(id: &str) {
    if Headless::is_running() {
        test_phone::cancel(id);
    } else {
        platform::cancel(id);
    }
}

/// Gets ready for the notifications that open the app. `aratu::run` calls it.
#[doc(hidden)]
pub fn prepare() {
    platform::prepare();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_notification_has_its_own_id() {
        let (first, second) = (Notification::new("Tide"), Notification::new("Tide"));
        assert_ne!(first.id, second.id);
        assert_eq!(first.id("tide"), second.id("tide"));
    }
}

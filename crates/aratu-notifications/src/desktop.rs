//! Linux and Windows.

use std::time::Duration;

use aratu_system::Permission;
use aratu_ui::ReplySender;

use crate::Notification;

pub(crate) fn show(_notification: Notification, _delay: Duration) {}

pub(crate) fn permission() -> Permission {
    Permission::Denied
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    sender.send(());
}

pub(crate) fn cancel(_id: &str) {}

pub(crate) fn prepare() {}

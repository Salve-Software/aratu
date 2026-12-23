//! Linux and Windows.

use std::time::Duration;

use aratu_ui::ReplySender;

use crate::Notification;

pub(crate) fn show(_notification: Notification, _delay: Duration) {}

pub(crate) fn request_permission(sender: ReplySender<bool>) {
    sender.send(false);
}

pub(crate) fn cancel(_id: &str) {}

pub(crate) fn prepare() {}

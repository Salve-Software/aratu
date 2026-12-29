//! Linux and Windows.

use aratu_system::Permission;
use aratu_ui::ReplySender;

use crate::{Notification, When};

pub(crate) fn show(_notification: &Notification, _when: &When) {}

pub(crate) fn permission() -> Permission {
    Permission::Denied
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    sender.send(());
}

pub(crate) fn cancel(_id: &str) {}

pub(crate) fn prepare() {}

pub(crate) fn dismiss_all() {}

pub(crate) fn set_badge(_count: u32) {}

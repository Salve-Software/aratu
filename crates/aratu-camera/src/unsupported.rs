//! Linux and Windows.

use std::path::PathBuf;

use aratu_system::Permission;
use aratu_ui::{NativeView, ReplySender};

use crate::{Facing, Preview as SharedPreview};

pub(crate) struct Preview;

impl Preview {
    pub(crate) fn set_facing(&self, _facing: Facing) {}

    pub(crate) fn set_torch(&self, _is_on: bool) {}

    pub(crate) fn take_photo(&self, sender: ReplySender<Option<PathBuf>>) {
        sender.send(None);
    }
}

pub(crate) fn native_view(_preview: SharedPreview, _options: (Facing, bool)) -> NativeView {
    NativeView::default()
}

pub(crate) fn permission() -> Permission {
    Permission::Denied
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    sender.send(());
}

pub(crate) fn open_camera(sender: ReplySender<Option<PathBuf>>) {
    sender.send(None);
}

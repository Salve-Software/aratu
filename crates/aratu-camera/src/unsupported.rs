//! Linux and Windows.

use std::path::PathBuf;

use aratu_system::Permission;
use aratu_ui::{NativeView, ReplySender};

#[cfg(feature = "codes")]
use crate::codes::CodeWatch;
use crate::{Facing, Options, Preview as SharedPreview};

pub(crate) enum Preview {}

impl Preview {
    pub(crate) fn set_facing(&self, _facing: Facing) {
        match *self {}
    }

    pub(crate) fn set_torch(&self, _is_on: bool) {
        match *self {}
    }

    pub(crate) fn take_photo(&self, _sender: ReplySender<Option<PathBuf>>) {
        match *self {}
    }

    #[cfg(feature = "codes")]
    pub(crate) fn watch(&self, _watch: &CodeWatch) {
        match *self {}
    }
}

pub(crate) fn native_view(_preview: SharedPreview, _options: Options) -> NativeView {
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

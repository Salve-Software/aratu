//! Linux and Windows.

use std::path::Path;

use aratu_system::Permission;
use aratu_ui::ReplySender;

pub(crate) enum Engine {}

impl crate::worker::Engine for Engine {
    fn begin(_file: &Path) -> Option<Self> {
        None
    }

    fn go_on(&mut self) -> bool {
        match *self {}
    }

    fn pause(&mut self) {
        match *self {}
    }

    fn is_going(&self) -> bool {
        match *self {}
    }

    fn decibels(&mut self) -> f32 {
        match *self {}
    }

    fn end(self) -> bool {
        match self {}
    }
}

pub(crate) fn permission() -> Permission {
    Permission::Denied
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    sender.send(());
}

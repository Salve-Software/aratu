//! Linux and Windows, which do not know where they are.

use aratu_system::Permission;
use aratu_ui::{ReplySender, Sender};

use crate::news::Told;
use crate::{Accuracy, Error};

pub(crate) struct Updates {
    pub(crate) can_be_exact: bool,
}

impl Updates {
    pub(crate) fn start(_accuracy: Accuracy, teller: Sender<Told>) -> Self {
        teller.send(Err(Error::NotFound));
        Self {
            can_be_exact: false,
        }
    }
}

pub(crate) fn permission() -> Permission {
    Permission::Denied
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    sender.send(());
}

pub(crate) fn is_turned_on() -> bool {
    false
}

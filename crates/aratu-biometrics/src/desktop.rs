//! Linux and Windows, which tell an app nothing of it.

use aratu_ui::ReplySender;

use crate::{Error, Method};

pub(crate) fn method() -> Method {
    Method::Nothing
}

pub(crate) fn ask(_reason: &str, _does_code_count: bool, sender: ReplySender<Result<(), Error>>) {
    sender.send(Err(Error::NotSetUp));
}

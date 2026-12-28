//! Linux and Windows.

use std::future::{Ready, ready};

pub(crate) fn sign_in(_url: &str, _scheme: &str) -> Ready<Option<String>> {
    ready(None)
}

//! Transfers on a computer: they go on as long as the app runs, and when it opens again.

use aratu_ui::{ReplySender, Sender};

use crate::carrier;
use crate::center::News;
use crate::record::{Id, Record, Terms};
use crate::store::Store;

pub(crate) fn prepare() {}

pub(crate) fn listen(words: Sender<News>) {
    carrier::listen(words);
}

pub(crate) fn network_changed(is_there: bool) {
    carrier::network_changed(is_there);
}

pub(crate) fn begin(record: &Record) {
    carrier::begin(Store::of_this_app(), record);
}

pub(crate) fn tidy(_terms: Terms) {}

pub(crate) fn halt(id: Id, over: ReplySender<()>) {
    carrier::halt(id, over);
}

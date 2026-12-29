//! Linux and Windows.

use aratu_ui::ReplySender;

pub(crate) struct OpenPage;

pub(crate) fn open(_: &str, _: &str, _sender: ReplySender<Option<String>>) -> OpenPage {
    OpenPage
}

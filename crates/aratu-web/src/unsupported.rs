//! For platforms where the shell shows no native views yet.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{NativeView, Sender};

use crate::{Command, Controller, PageState};

pub(crate) enum WebView {}

impl WebView {
    pub(crate) fn execute(&self, _command: Command) {
        match *self {}
    }
}

pub(crate) fn native_view(
    _controller: Rc<RefCell<Controller>>,
    _state: Sender<PageState>,
) -> NativeView {
    NativeView::default()
}

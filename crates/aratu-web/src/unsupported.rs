//! For platforms where the shell shows no native views yet.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{NativeView, Sender};

use crate::controller::{Command, Controller, Execute};
use crate::event::PageEvent;

#[derive(Default)]
pub(crate) struct Store(());

pub(crate) enum WebView {}

impl Execute for WebView {
    fn execute(&self, _command: Command) {
        match *self {}
    }
}

pub(crate) fn native_view(
    _controller: Rc<RefCell<Controller>>,
    _events: Sender<PageEvent>,
) -> NativeView {
    NativeView::default()
}

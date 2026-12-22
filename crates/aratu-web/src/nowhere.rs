//! Where the shell shows no views of the system's yet.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{NativeView, Teller};

use crate::{Desk, News, Order};

pub(crate) enum Browser {}

impl Browser {
    pub(crate) fn obey(&self, _order: Order) {
        match *self {}
    }
}

pub(crate) fn view(_desk: Rc<RefCell<Desk>>, _news: Teller<News>) -> NativeView {
    NativeView::default()
}

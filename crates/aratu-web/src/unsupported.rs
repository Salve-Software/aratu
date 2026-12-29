//! For platforms where the shell shows no native views yet: a page there says that it does not load.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{NativeView, Sender, on_cleanup};

use crate::LoadError;
use crate::controller::{Command, Controller, Execute};
use crate::event::PageEvent;
use crate::view::View;

#[derive(Default)]
pub(crate) struct Store(());

pub(crate) struct WebView(Sender<PageEvent>);

impl Execute for WebView {
    fn execute(&self, command: Command) {
        if let Command::Load(source) = command {
            self.0.send(PageEvent::Failed(LoadError {
                url: source.address().unwrap_or_default().to_owned(),
                message: "this system has no web view for an app".into(),
                code: 0,
            }));
        }
    }
}

pub(crate) fn native_view(
    controller: Rc<RefCell<Controller>>,
    events: Sender<PageEvent>,
) -> NativeView {
    controller
        .borrow_mut()
        .attach(View::OfSystem(WebView(events)));
    on_cleanup(move || controller.borrow_mut().detach());
    NativeView::default()
}

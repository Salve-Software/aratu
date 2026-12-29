//! What shows a page: the web view of the system, or the page of a test. Which of the two is asked each time,
//! so that the linker finds the answer in an app and leaves out what is for tests (ADR-0121).

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{Headless, NativeView, Sender, on_cleanup};

use crate::controller::{Command, Controller, Execute};
use crate::event::PageEvent;
use crate::platform;
use crate::test_browser::TestPage;

#[cfg_attr(
    not(any(target_vendor = "apple", target_os = "android")),
    expect(dead_code, reason = "this platform has no web view")
)]
pub(crate) enum View {
    OfSystem(platform::WebView),
    OfTest(Rc<TestPage>),
}

impl Execute for View {
    fn execute(&self, command: Command) {
        match self {
            Self::OfTest(page) if Headless::is_asked() => page.execute(command),
            Self::OfSystem(web_view) => web_view.execute(command),
            Self::OfTest(_) => {}
        }
    }

    fn loses_texts(&self) -> bool {
        matches!(self, Self::OfSystem(web_view) if web_view.loses_texts())
    }
}

pub(crate) fn show(controller: Rc<RefCell<Controller>>, events: Sender<PageEvent>) -> NativeView {
    if !Headless::is_asked() {
        return platform::native_view(controller, events);
    }
    let page = TestPage::open(controller.borrow().rules.clone(), events);
    controller
        .borrow_mut()
        .attach(View::OfTest(Rc::clone(&page)));
    on_cleanup(move || {
        controller.borrow_mut().detach();
        page.close();
    });
    NativeView::default()
}

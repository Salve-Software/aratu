//! What shows a page: the web view of the system, or the page of a test. Which of the two is asked in one place,
//! so that the linker finds the answer in an app and leaves out what is for tests (ADR-0121).

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{Headless, NativeView, Sender, on_cleanup};

use crate::controller::Controller;
use crate::event::PageEvent;
use crate::platform;
use crate::test_browser::TestPage;

pub(crate) fn show(controller: Rc<RefCell<Controller>>, events: Sender<PageEvent>) -> NativeView {
    if !Headless::is_asked() {
        return platform::native_view(controller, events);
    }
    let page = TestPage::open(controller.borrow().rules.clone(), events);
    controller.borrow_mut().attach(Rc::clone(&page));
    on_cleanup(move || {
        controller.borrow_mut().detach();
        page.close();
    });
    NativeView::default()
}

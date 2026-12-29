//! The work of the app, which is done where it is open, or else on a thread without a screen.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use aratu_ui::{Headless, Task, sleep, spawn};

use crate::{Wake, platform};

pub(crate) type Working = Pin<Box<dyn Future<Output = ()>>>;
type Work = Box<dyn Fn(Wake) -> Working>;

// The systems end the process of an app that takes half a minute.
pub(crate) const LONGEST: Duration = Duration::from_secs(25);

thread_local! {
    static WORK: RefCell<Option<Rc<Work>>> = const { RefCell::new(None) };
}

pub(crate) fn set(work: Work) {
    WORK.set(Some(Rc::new(work)));
}

/// Returns whether the app does something while nobody sees it.
#[doc(hidden)]
pub fn has_work() -> bool {
    WORK.with_borrow(Option::is_some)
}

pub(crate) fn work_for(wake: Wake) -> Option<Working> {
    let work = WORK.with_borrow(Clone::clone);
    work.map(|work| work(wake))
}

/// Does the work of the app with what its server said, whether it has a screen or not. `done` is called once the
/// process may end, and at once if the app has no such work.
#[doc(hidden)]
pub fn begin(data: BTreeMap<String, String>, done: impl FnOnce() + 'static) {
    let wake = Wake { data };
    if Headless::is_running() {
        came(wake, |_| done());
    } else {
        platform::begin(wake, done);
    }
}

pub(crate) fn came(wake: Wake, done: impl FnOnce(bool) + 'static) -> Option<Task> {
    let Some(working) = work_for(wake) else {
        done(false);
        return None;
    };
    Some(spawn(async move { done(ends_in_time(working).await) }))
}

async fn ends_in_time(mut working: Working) -> bool {
    let mut too_long = pin!(sleep(LONGEST));
    poll_fn(|cx| match working.as_mut().poll(cx) {
        Poll::Ready(()) => Poll::Ready(true),
        Poll::Pending => too_long.as_mut().poll(cx).map(|()| false),
    })
    .await
}

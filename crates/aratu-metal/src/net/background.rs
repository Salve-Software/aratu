//! News of a session that the system carries on. It opens the app out of sight for them, if it has ended.

use std::cell::{Cell, RefCell};

use block2::{DynBlock, RcBlock};
use dispatch2::DispatchQueue;
use objc2_foundation::NSString;

type Named = (&'static str, fn());

thread_local! {
    static ON_NEWS: Cell<Option<Named>> = const { Cell::new(None) };
    static WAITING: RefCell<Vec<RcBlock<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Calls `open` on the main thread when the system has news of the background session of this name. It opens the
/// session, and `all_was_told` has to follow.
pub fn on_news(name: &'static str, open: fn()) {
    ON_NEWS.set(Some((name, open)));
}

/// Tells the system that the app took note of its news and may rest, from any thread.
pub fn all_was_told() {
    DispatchQueue::main().exec_async(|| {
        for done in WAITING.take() {
            done.call(());
        }
    });
}

// Another library in the app may have a session of its own, which it tells by itself.
pub(crate) fn came(name: &NSString, done: &DynBlock<dyn Fn()>) {
    let own = ON_NEWS.get().filter(|(own, _)| name.to_string() == *own);
    let Some((_, open)) = own else {
        return done.call(());
    };
    WAITING.with_borrow_mut(|waiting| waiting.push(done.copy()));
    open();
}

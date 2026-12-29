//! An app in a view that another app shows, one of several on the main thread.

use std::ffi::c_void;

use aratu_metal::host::Host;
use aratu_metal::host::turns::AppId;
use aratu_metal::uikit;

use super::{State, waker_of};
use crate::{App, Config, Error, Waker};

/// Returns a `UIView` with a reference that is the caller's. Once it is shown, `start` makes the app, which
/// is the current one of the thread from then on. The waker is that of the app.
pub fn open_view<A: App + 'static>(
    start: impl FnOnce(Waker) -> Result<(Config, A), Error> + 'static,
) -> *mut c_void {
    uikit::open_view(move |app: AppId| {
        let waker = waker_of(app);
        match start(waker.clone()) {
            Ok((config, own)) => {
                let state: Box<dyn Host> = Box::new(State::new(config, own, waker));
                Some(state)
            }
            Err(error) => {
                eprintln!("aratu: {error}");
                None
            }
        }
    })
}

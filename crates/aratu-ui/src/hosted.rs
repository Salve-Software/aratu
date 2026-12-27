//! The app as a screen of another one, which shows its view.

#[cfg(target_os = "ios")]
use std::ffi::c_void;

use aratu_shell::{App, Config, Error, Waker};

use crate::apps::OpenApp;
use crate::back::WayBack;
use crate::screen::ScreenApp;
use crate::{around, provide, root};

/// Returns a `UIView` with a reference that is the caller's. The app of `run` opens in it once it is shown.
#[cfg(target_os = "ios")]
pub fn open_view(run: fn() -> Result<(), Error>) -> *mut c_void {
    aratu_shell::open_view(move |waker| open_app(run, waker))
}

/// Opens the app of `run` in the activity of this thread.
#[cfg(target_os = "android")]
pub fn open_in_activity(run: fn() -> Result<(), Error>) {
    if let Err(error) = aratu_shell::open_in_activity(|waker| open_app(run, waker)) {
        eprintln!("aratu: {error}");
    }
}

/// Opens the app of `run` as one of several on this thread, where none is current. It is, from then on.
pub fn open_app(
    run: impl FnOnce() -> Result<(), Error>,
    waker: Waker,
) -> Result<(Config, impl App), Error> {
    let mut place = OpenApp::new(waker);
    place.begin_turns();
    let (config, build) = root::opened_by(run)?;
    let font = config.font;
    let build = move || {
        provide(WayBack(Box::new(around::can_leave)));
        build()
    };
    let app = ScreenApp::new(Box::new(build), font, |_| false);
    Ok((config, app.one_of_several(place)))
}

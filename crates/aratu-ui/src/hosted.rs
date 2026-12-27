//! The app as a screen of another one, which shows its view.

use aratu_shell::{App, Config, Error, Waker};

use crate::apps::OpenApp;
use crate::back::{WayBack, on_back};
use crate::screen::ScreenApp;
use crate::{around, provide, root};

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
        leave_by_going_back();
        build()
    };
    let app = ScreenApp::new(Box::new(build), font, |_| false);
    Ok((config, app.one_of_several(place)))
}

// From the first screen the way back leads to the app around.
fn leave_by_going_back() {
    provide(WayBack(Box::new(around::can_leave)));
    on_back(around::can_leave, around::leave);
}

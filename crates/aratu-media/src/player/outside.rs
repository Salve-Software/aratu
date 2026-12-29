//! What a player does while nobody sees the app.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use aratu_ui::{Headless, Ignorable, background, fact, fetch, spawn};

use super::{Inner, Player};
use crate::controls::{self, NowPlaying, Shown};
use crate::{MediaSource, platform};

type Handler = Box<dyn FnMut()>;

#[derive(Default)]
pub(super) struct Outside {
    what: RefCell<Option<Rc<NowPlaying>>>,
    artwork: RefCell<Option<Arc<[u8]>>>,
    on_next: RefCell<Option<Handler>>,
    on_previous: RefCell<Option<Handler>>,
}

// One that is set by the handler itself stays.
fn call(handler: &RefCell<Option<Handler>>) {
    let Some(mut called) = handler.take() else {
        return;
    };
    called();
    handler.borrow_mut().get_or_insert(called);
}

fn may_go_on_out_of_sight() -> bool {
    let ask = platform::controls::may_go_on_out_of_sight;
    fact(|| "a player goes on out of sight".into(), ask)
}

fn tell_who_stops_out_of_sight() {
    if cfg!(debug_assertions) && !may_go_on_out_of_sight() {
        eprintln!(
            "aratu: this app stops playing once nobody sees it, as the phone was not told of it: add \
             `background-audio = true` under `[package.metadata.aratu]` in `Cargo.toml`"
        );
    }
}

async fn file_of(source: MediaSource) -> Option<Arc<[u8]>> {
    match source {
        MediaSource::Url(url) => {
            let response = fetch(&*url).await.ok()?;
            Some(response.ok().ok()?.body.into())
        }
        MediaSource::File(path) => {
            let read = move || std::fs::read(path).ok();
            background(read).await.map(Into::into)
        }
        MediaSource::Static(bytes) => Some(bytes.into()),
        MediaSource::Bytes(bytes) => Some(bytes),
    }
}

impl Player {
    /// Shows this of it on the lock screen, with buttons, and lets it go on out of sight. The app needs
    /// `background-audio = true` under `[package.metadata.aratu]` for that.
    pub fn set_now_playing(self, what: impl Into<NowPlaying>) {
        let Some(inner) = self.inner() else { return };
        let what = Rc::new(what.into());
        *inner.outside.what.borrow_mut() = Some(Rc::clone(&what));
        inner.outside.artwork.take();
        self.show_outside(&inner);
        if !Headless::is_asked() {
            tell_who_stops_out_of_sight();
            inner.scope.run(|| spawn(self.show_artwork_of(what)));
        }
    }

    async fn show_artwork_of(self, what: Rc<NowPlaying>) {
        let file = match what.artwork.clone() {
            Some(source) => file_of(source).await,
            None => return,
        };
        let Some(inner) = self.inner() else { return };
        let is_still_shown =
            (inner.outside.what.borrow().as_ref()).is_some_and(|shown| Rc::ptr_eq(shown, &what));
        if is_still_shown {
            *inner.outside.artwork.borrow_mut() = file;
            self.show_outside(&inner);
        }
    }

    /// Called for the button to the next one, on the lock screen, on headphones or in a car. There is none
    /// without this.
    pub fn on_next<R: Ignorable>(self, mut handler: impl FnMut() -> R + 'static) {
        let Some(inner) = self.inner() else { return };
        *inner.outside.on_next.borrow_mut() = Some(Box::new(move || drop(handler())));
        self.show_outside(&inner);
    }

    /// Called for the button to the one before.
    pub fn on_previous<R: Ignorable>(self, mut handler: impl FnMut() -> R + 'static) {
        let Some(inner) = self.inner() else { return };
        *inner.outside.on_previous.borrow_mut() = Some(Box::new(move || drop(handler())));
        self.show_outside(&inner);
    }

    pub(crate) fn go_next(self) {
        if let Some(inner) = self.inner() {
            call(&inner.outside.on_next);
        }
    }

    pub(crate) fn go_previous(self) {
        if let Some(inner) = self.inner() {
            call(&inner.outside.on_previous);
        }
    }

    pub(super) fn goes_on_out_of_sight(self) -> bool {
        let is_shown = |inner: Rc<Inner>| inner.outside.what.borrow().is_some();
        self.inner().is_some_and(is_shown) && (Headless::is_asked() || may_go_on_out_of_sight())
    }

    pub(super) fn show_outside(self, inner: &Inner) {
        let Some(what) = inner.outside.what.borrow().clone() else {
            return;
        };
        let shown = {
            let mut playback = inner.playback.borrow_mut();
            playback.look();
            Shown {
                what,
                artwork: inner.outside.artwork.borrow().clone(),
                doing: playback.doing(),
                position: playback.position(),
                duration: playback.duration(),
                speed: playback.settings().speed,
                has_next: inner.outside.on_next.borrow().is_some(),
                has_previous: inner.outside.on_previous.borrow().is_some(),
            }
        };
        controls::follow(self, shown);
    }
}

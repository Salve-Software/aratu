//! The film of a player, and who sees it.

use aratu_ui::{Element, native};

use super::Player;
use crate::playback::PlayerState;

impl Player {
    // Only one that began has a view, which costs more than an image does.
    pub(crate) fn needs_view(self) -> bool {
        let is_loading = || self.state.with(|state| *state == PlayerState::Loading);
        self.has_begun.get()
            && (self.loaded.with(|loaded| loaded.film_size.is_some()) || is_loading())
    }

    pub(crate) fn shows_film(self) -> bool {
        self.shows_film.get()
    }

    #[track_caller]
    pub(crate) fn film_view(self) -> Element {
        let view = self.inner().map(|inner| {
            let mut playback = inner.playback.borrow_mut();
            playback.engine.film_view()
        });
        native(view.unwrap_or_default())
    }

    // The same film may be in a feed and on the page over it.
    pub(crate) fn note_viewer(self, is_there: bool) {
        let Some(inner) = self.inner() else { return };
        let before = inner.viewers.get();
        let now = if is_there { before + 1 } else { before - 1 };
        inner.viewers.set(now);
        if now == 0 && !self.goes_on_out_of_sight() {
            self.pause();
        }
    }

    pub(crate) fn note_element(self, is_there: bool) {
        let Some(inner) = self.inner() else { return };
        let before = inner.elements.get();
        let now = if is_there { before + 1 } else { before - 1 };
        inner.elements.set(now);
        inner.playback.borrow_mut().engine.set_viewed(now > 0);
    }
}

//! Linux and Windows, where nothing plays yet.

use crate::engine::SystemEngine;
use crate::event::{Error, Event, Tell, Told};
use crate::source::Place;

pub(crate) struct Engine(Tell);

impl SystemEngine for Engine {
    fn new(tell: Tell) -> Self {
        Self(tell)
    }

    fn open(&self, load: u32, _place: &Place) {
        (self.0)(Told {
            load,
            event: Event::Failed(Error::Unsupported),
        });
    }
}

pub(crate) mod session {
    use crate::session::{News, TellNews};

    pub(crate) fn ask(tell: TellNews) {
        tell(News::Granted);
    }

    pub(crate) fn leave() {}
}

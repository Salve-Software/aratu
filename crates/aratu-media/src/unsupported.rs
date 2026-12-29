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

pub(crate) mod controls {
    use crate::controls::{Shown, TellPress};

    pub(crate) fn show(_shown: &Shown, _tell: TellPress) {}

    pub(crate) fn hide() {}

    pub(crate) fn may_go_on_out_of_sight() -> bool {
        true
    }
}

pub(crate) mod session {
    use crate::session::{News, TellNews};

    pub(crate) fn ask(tell: TellNews) {
        tell(News::Granted);
    }

    pub(crate) fn leave() {}
}

pub(crate) mod sounds {
    use crate::MediaSource;

    pub(crate) fn load(_number: u32, _source: MediaSource) {}

    pub(crate) fn play(_number: u32, _volume: f32) {}

    pub(crate) fn unload(_number: u32) {}
}

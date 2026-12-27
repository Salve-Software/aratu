//! What plays, on a phone or in a test. Each function asks which of the two it is, so that the linker
//! finds the answer in an app and leaves out what is for tests (ADR-0121).

use std::time::Duration;

use aratu_ui::Headless;

use crate::event::{Error, Event, Tell, Told};
use crate::source::Place;
use crate::{MediaSource, platform, test_phone};

// What a system plays with. What only some of them need does nothing on the others.
pub trait SystemEngine {
    fn new(tell: Tell) -> Self;
    fn open(&self, load: u32, place: &Place);
    fn unload(&self) {}
    fn play(&self, _speed: f32) {}
    fn pause(&self) {}
    fn seek(&self, _to: Duration) {}
    fn set_volume(&self, _volume: f32) {}
    fn set_looping(&self, _is_looping: bool) {}

    fn position(&self) -> Option<Duration> {
        None
    }
}

pub(crate) struct Engine {
    tell: Tell,
    load: u32,
    on_phone: Option<platform::Engine>,
    in_test: u32,
}

impl Engine {
    pub(crate) fn new(tell: Tell) -> Self {
        let in_test = if Headless::is_running() {
            test_phone::add_player(tell.clone())
        } else {
            0
        };
        Self {
            tell,
            load: 0,
            on_phone: None,
            in_test,
        }
    }

    pub(crate) fn test_number(&self) -> u32 {
        self.in_test
    }

    pub(crate) fn has_loaded(&self, load: u32) -> bool {
        self.load == load
    }

    pub(crate) fn unload(&mut self) {
        self.load += 1;
        if Headless::is_running() {
            test_phone::unload(self.in_test);
        } else if let Some(phone) = &self.on_phone {
            phone.unload();
        }
    }

    pub(crate) fn close(&mut self) {
        self.unload();
        self.on_phone = None;
        if Headless::is_running() {
            test_phone::remove_player(self.in_test);
        }
    }

    fn phone(&mut self) -> &platform::Engine {
        let tell = &self.tell;
        self.on_phone
            .get_or_insert_with(|| platform::Engine::new(tell.clone()))
    }

    pub(crate) fn open(&mut self, place: &Place) {
        let load = self.load;
        self.phone().open(load, place);
    }

    pub(crate) fn open_in_test(&self, source: &MediaSource) {
        test_phone::open(self.in_test, self.load, source);
    }

    pub(crate) fn fail(&self, error: Error) {
        (self.tell)(Told {
            load: self.load,
            event: Event::Failed(error),
        });
    }

    pub(crate) fn play(&self, speed: f32) {
        if Headless::is_running() {
            test_phone::play(self.in_test, speed);
        } else if let Some(phone) = &self.on_phone {
            phone.play(speed);
        }
    }

    pub(crate) fn pause(&self) {
        if Headless::is_running() {
            test_phone::pause(self.in_test);
        } else if let Some(phone) = &self.on_phone {
            phone.pause();
        }
    }

    pub(crate) fn seek(&self, to: Duration) {
        if Headless::is_running() {
            test_phone::seek(self.in_test, to);
        } else if let Some(phone) = &self.on_phone {
            phone.seek(to);
        }
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        if Headless::is_running() {
            test_phone::set_volume(self.in_test, volume);
        } else if let Some(phone) = &self.on_phone {
            phone.set_volume(volume);
        }
    }

    pub(crate) fn set_looping(&self, is_looping: bool) {
        if Headless::is_running() {
            test_phone::set_looping(self.in_test, is_looping);
        } else if let Some(phone) = &self.on_phone {
            phone.set_looping(is_looping);
        }
    }

    pub(crate) fn position(&self) -> Option<Duration> {
        if Headless::is_running() {
            test_phone::position(self.in_test)
        } else {
            self.on_phone.as_ref()?.position()
        }
    }
}

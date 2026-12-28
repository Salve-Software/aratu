//! Decoded images while a tape is made or played: they are let in as a call begins, and not in the middle
//! of a flush.

use std::time::{Duration, Instant};

use aratu_image::Decoded;

use super::decoded::DecodedImages;
use crate::host::keeping_rest;
use crate::tape;

const LOOKS_EACH: Duration = Duration::from_micros(200);

#[derive(Default)]
pub(super) struct Taped {
    let_in: Vec<Decoded>,
    early: Vec<Decoded>,
}

impl DecodedImages {
    pub(super) fn take_finished(&mut self) -> Vec<Decoded> {
        if tape::is_on() {
            return std::mem::take(&mut self.taped.let_in);
        }
        let decoder = self.decoder.as_ref();
        decoder.map_or_else(Vec::new, |decoder| decoder.finished().collect())
    }

    fn is_awaited(&self, id: u64) -> bool {
        self.requests.contains_key(&id) || self.awaits_next_frame(id)
    }

    fn look(&mut self, id: u64) -> bool {
        if let Some(decoder) = &self.decoder {
            self.taped.early.extend(decoder.finished());
        }
        let early = &mut self.taped.early;
        let at = early.iter().position(|decoded| decoded.id == id);
        let Some(at) = at else { return false };
        let decoded = early.remove(at);
        self.taped.let_in.push(decoded);
        true
    }
}

pub(crate) fn let_all_in() -> Vec<u64> {
    keeping_rest(|host| {
        let images = &mut host.pictures.decoded;
        let Some(decoder) = &images.decoder else {
            return Vec::new();
        };
        let finished: Vec<Decoded> = decoder.finished().collect();
        let numbers = finished.iter().map(|decoded| decoded.id).collect();
        images.taped.let_in.extend(finished);
        numbers
    })
}

pub(crate) fn let_in(id: u64, longest: Duration) -> bool {
    let until = Instant::now() + longest;
    let is_awaited = keeping_rest(|host| host.pictures.decoded.is_awaited(id));
    while is_awaited && Instant::now() < until {
        if keeping_rest(|host| host.pictures.decoded.look(id)) {
            return true;
        }
        std::thread::sleep(LOOKS_EACH);
    }
    false
}

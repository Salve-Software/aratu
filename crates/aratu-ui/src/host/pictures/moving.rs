//! The images that move. While one frame shows, a worker decodes the next one, and none is decoded
//! for an image that nobody sees.

use std::time::{Duration, Instant};

use aratu_image::{Decoded, Made, Movement, Shot};
use aratu_reactive::untrack;
use aratu_scene::{Rect, Scene};
use aratu_shell::AppState;

use super::decoded::{DecodedImages, ImageKey, LoadState, Texels};
use super::{Mark, Pictures, ShownImage};
use crate::clock;
use crate::host::Host;
use crate::host::culling::overlap;
use crate::host::environment::app_state;

pub(super) struct Moving {
    key: ImageKey,
    lasts: Duration,
    next_due: Option<Instant>,
    next: Option<Shot>,
    movement_unless_asked: Option<Movement>,
    asked_as: u64,
    bytes: usize,
}

impl Moving {
    #[cold]
    #[inline(never)]
    pub(super) fn begin(
        all: &mut Vec<Self>,
        key: ImageKey,
        (lasts, movement): (Duration, Movement),
    ) {
        all.push(Self {
            key,
            lasts,
            next_due: None,
            next: None,
            bytes: movement.bytes(),
            movement_unless_asked: Some(movement),
            asked_as: 0,
        });
    }

    pub(super) fn is_of(&self, key: &ImageKey) -> bool {
        self.key == *key
    }

    fn waits_for_worker(&self) -> bool {
        self.next.is_none() && self.next_due.is_some_and(|due| due <= clock::now())
    }
}

impl Pictures {
    pub(crate) fn has_any_that_moves(&self) -> bool {
        !self.decoded.moving.is_empty()
    }

    #[cold]
    pub(crate) fn next_frame_due(&self) -> Option<Instant> {
        let moving = self.decoded.moving.iter();
        let ready = moving.filter(|moving| !moving.waits_for_worker());
        ready.filter_map(|moving| moving.next_due).min()
    }
}

impl DecodedImages {
    pub(super) fn moves(&self, key: &ImageKey) -> bool {
        self.moving.iter().any(|moving| moving.is_of(key))
    }

    pub(super) fn bytes_to_move(&self, key: &ImageKey) -> usize {
        let moving = self.moving.iter().find(|moving| moving.is_of(key));
        moving.map_or(0, |moving| moving.bytes)
    }

    pub(super) fn awaits_next_frame(&self, id: u64) -> bool {
        let is_asked = |moving: &Moving| moving.movement_unless_asked.is_none();
        let mut moving = self.moving.iter();
        moving.any(|moving| is_asked(moving) && moving.asked_as == id)
    }

    pub(super) fn is_a_frame_late(&self) -> bool {
        self.moving.iter().any(Moving::waits_for_worker)
    }

    #[cold]
    #[inline(never)]
    pub(super) fn take_next_frame(&mut self, decoded: Decoded) {
        let has_asked = |moving: &Moving| {
            moving.movement_unless_asked.is_none() && moving.asked_as == decoded.id
        };
        let Some(at) = self.moving.iter().position(has_asked) else {
            return;
        };
        let Some(((lasts, movement), made)) = decoded.moves.zip(decoded.made.ok()) else {
            self.moving.swap_remove(at);
            return;
        };
        self.moving[at].movement_unless_asked = Some(movement);
        self.moving[at].next = Some(Shot { made, lasts });
    }

    fn may_have_next_frame(&mut self, moving: &mut Moving, due: Instant) -> bool {
        if moving.next.is_some() {
            return true;
        }
        let Some(mut movement) = moving.movement_unless_asked.take() else {
            return true;
        };
        if clock::is_of_test() {
            moving.next = movement.next();
            moving.movement_unless_asked = Some(movement);
            return moving.next.is_some();
        }
        moving.asked_as = self.next_request;
        self.next_request += 1;
        if let Some(decoder) = &self.decoder {
            decoder.go_on(moving.asked_as, movement, due);
        }
        true
    }
}

impl Host {
    // In a test, the clock goes on for as long as workers take to decode, which nothing may show.
    #[cold]
    pub(crate) fn show_next_frames(&mut self, scene: &mut Scene) {
        let waits = clock::is_of_test() && self.pictures.decoded.is_any_decoding();
        let rests = waits || untrack(app_state) == AppState::Hidden;
        let mut moving = std::mem::take(&mut self.pictures.decoded.moving);
        moving.retain_mut(|moving| {
            if rests || !self.is_image_seen(scene, &moving.key) {
                moving.next_due = None;
                return true;
            }
            let due = self.show_if_due(scene, moving);
            self.pictures.decoded.may_have_next_frame(moving, due)
        });
        self.pictures.decoded.moving = moving;
    }

    fn show_if_due(&mut self, scene: &mut Scene, moving: &mut Moving) -> Instant {
        let now = clock::now();
        let due = *moving.next_due.get_or_insert(now + moving.lasts);
        let Some(Shot { made, lasts }) = moving.next.take_if(|_| due <= now) else {
            return due;
        };
        self.show_frame(scene, &moving.key, made);
        let is_far_behind = due + lasts <= now;
        let due = if is_far_behind { now } else { due } + lasts;
        (moving.lasts, moving.next_due) = (lasts, Some(due));
        due
    }

    fn show_frame(&mut self, scene: &mut Scene, key: &ImageKey, made: Made) {
        let (Made::Colors(image) | Made::Middle(image, _)) = made else {
            return;
        };
        let entry = self.pictures.decoded.entries.get_mut(key);
        let Some(LoadState::Ready(Texels::Image(shows))) = entry.map(|entry| &mut entry.state)
        else {
            return;
        };
        let now = scene.images.insert(image);
        let before = std::mem::replace(shows, now);
        for shown in self.pictures.shown.iter_mut().flatten() {
            let Some(image) = shown.image.as_mut().filter(|image| **image == before) else {
                continue;
            };
            *image = now;
            if let Some(Mark::Picture(mark)) = shown.mark {
                let pictures = &mut scene[shown.layer].pictures;
                if let Some(style) = pictures.style(mark) {
                    pictures.set_style(mark, style.with_image(now.slot()));
                }
            }
        }
        scene.images.remove(before);
    }

    fn is_image_seen(&self, scene: &Scene, key: &ImageKey) -> bool {
        let Some(Texels::Image(image)) = self.pictures.decoded.ready(key) else {
            return false;
        };
        let mut shown = self.pictures.shown.iter().flatten();
        shown.any(|shown| shown.image == Some(*image) && self.is_mark_seen(scene, shown))
    }

    // Now, or later on the way that the compositor plays.
    fn is_mark_seen(&self, scene: &Scene, shown: &ShownImage) -> bool {
        let Some(Mark::Picture(mark)) = shown.mark else {
            return false;
        };
        let layer = &scene[shown.layer];
        let Some(rect) = layer.pictures.rect(mark) else {
            return false;
        };
        let window = Rect::new(0.0, 0.0, self.view.0, self.view.1);
        let mut places = layer.placements_from(clock::now()).iter();
        places.any(|place| {
            let seen = place.visible_bounds(rect);
            seen.is_some_and(|seen| overlap(seen, window))
        })
    }
}

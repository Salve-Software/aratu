//! What the compositor plays by itself is where the app draws it frame by frame.

use std::time::{Duration, Instant};

use aratu_scene::{QuadKind, QuadStyle, Rect, Scene, Transform};

use crate::host::pictures::decoded::{images_done, is_any_decoding};
use crate::host::{testing, wishes};
use crate::{Headless, animation, clock, timer};

const PARTS_OF_THE_WAY: [f64; 3] = [0.15, 0.5, 0.9];
const LONGEST_WAY: f64 = 1.0;
const FRAME: Duration = Duration::from_nanos(8_333_333);
const FAINTEST: f32 = 0.05;
// In points. Frames have each part of what moves in whole pixels, and tracks have not.
const LEAST_PART: f32 = 4.0;
const SLACK: f32 = 1.5;

type What = [u64; 3];

#[derive(Clone, Debug)]
struct Shown {
    what: What,
    part: [f32; 4],
    opacity: f32,
    is_hidden: bool,
}

impl Shown {
    fn is_clear(&self) -> bool {
        let [_, _, w, h] = self.part;
        !self.is_hidden && self.opacity > FAINTEST && w > LEAST_PART && h > LEAST_PART
    }

    fn distance(&self, other: &Self) -> f32 {
        let sides = self.part.iter().zip(&other.part);
        let sides = sides.map(|(one, other)| (one - other).abs());
        sides.fold(20.0 * (self.opacity - other.opacity).abs(), f32::max)
    }
}

fn is_solid(style: &QuadStyle) -> bool {
    let has_corners = style.radii().largest() > 0.0;
    style.kind() == QuadKind::Box && style.fill.0[3] == u8::MAX && !has_corners
}

fn shown_at(scene: &Scene, now: Instant) -> Vec<Shown> {
    let (width, height, _) = testing::view();
    let window = Rect::new(0.0, 0.0, width, height);
    let mut shown = Vec::new();
    for id in scene.order() {
        let layer = &scene[*id];
        let place = layer.placement_at(now);
        let is_whole = place.opacity == 1.0 && place.transform == Transform::IDENTITY;
        let mut show = |rect: Rect, what: What, is_solid: bool| {
            let seen = place
                .visible_bounds(rect)
                .and_then(|seen| seen.intersection(window));
            if let Some(Rect { x, y, w, h }) = seen.filter(|_| rect.w > 0.0 && rect.h > 0.0) {
                if is_solid && is_whole && w > width - SLACK && h > height - SLACK {
                    let under = shown.iter_mut();
                    under.for_each(|it: &mut Shown| it.is_hidden = true);
                }
                let (part, opacity) = ([x, y, w, h], place.opacity);
                shown.push(Shown {
                    what,
                    part,
                    opacity,
                    is_hidden: false,
                });
            }
        };
        let color = |bytes: [u8; 4]| u64::from(u32::from_le_bytes(bytes));
        for (rect, style) in layer.quads.rects().iter().zip(layer.quads.styles()) {
            let what = [0, color(style.fill.0), color(style.border_color.0)];
            if what != [0; 3] {
                show(*rect, what, is_solid(style));
            }
        }
        for (rect, style) in layer.pictures.rects().iter().zip(layer.pictures.styles()) {
            let [.., width, height] = style.source;
            show(*rect, [1, width.into(), height.into()], false);
        }
        for (rect, style) in layer.glyphs.rects().iter().zip(layer.glyphs.styles()) {
            show(*rect, [2, color(style.color.0), 0], false);
        }
    }
    shown
}

fn not_in(those: &[Shown], others: &[Shown]) -> Vec<Shown> {
    let is_missing = |one: &&Shown| {
        let is_it = |it: &Shown| it.what == one.what && one.distance(it) <= SLACK;
        one.is_clear() && !others.iter().any(is_it)
    };
    those.iter().filter(is_missing).take(4).cloned().collect()
}

fn next_call(scene: &Scene) -> Option<Instant> {
    let tracks = scene.order().iter().filter_map(|id| scene[*id].track());
    let ending = tracks.filter(|track| !track.repeats());
    let calls = [
        ending.map(|track| track.start() + track.duration()).max(),
        wishes::wishes().next_call,
        animation::first_end(),
        timer::next(),
    ];
    calls.into_iter().flatten().min()
}

type ThreeFrames = [Vec<Shown>; 3];

// What is there or not from one frame to the next may be a frame early, or late.
fn shown_around(scene: &Scene, now: Instant) -> ThreeFrames {
    let before = now
        .checked_sub(FRAME)
        .expect("the clock is far from its start");
    [now, before, now + FRAME].map(|at| shown_at(scene, at))
}

fn expect_alike(played: &ThreeFrames, drawn: &[Shown], when: &str) {
    let apart = |played: &[Shown]| (not_in(played, drawn), not_in(drawn, played));
    let is_alike = |played: &Vec<Shown>| {
        let (extra, missing) = apart(played);
        extra.is_empty() && missing.is_empty()
    };
    if played.iter().any(is_alike) {
        return;
    }
    let (extra, missing) = apart(&played[0]);
    let counts = format!("{} are played and {} drawn", played[0].len(), drawn.len());
    panic!("{when}: {counts}\nonly played: {extra:?}\nonly drawn: {missing:?}");
}

pub(super) fn expect_to_take_back_what_shows(phone: &mut Headless, when: &str) {
    let (now, images) = (clock::now(), images_done());
    let played = shown_around(phone.scene(), now);
    phone.take_back();
    if images_done() == images {
        let drawn = shown_at(phone.scene(), now);
        expect_alike(&played, &drawn, &format!("{when}, taken back"));
    }
}

pub(super) fn expect_to_play_as_drawn(phone: &mut Headless, when: &str) {
    if is_any_decoding() {
        return;
    }
    let images = images_done();
    let played = phone.see_played(|scene| {
        let now = clock::now();
        let way = (next_call(scene).unwrap_or(now) - now).as_secs_f64();
        PARTS_OF_THE_WAY.map(|part| {
            let frames = (part * way.min(LONGEST_WAY) / FRAME.as_secs_f64()).floor();
            let there = now + FRAME * frames as u32;
            (there, shown_around(scene, there))
        })
    });
    for (there, played) in played.into_iter().flatten() {
        phone.advance((there - clock::now()).as_secs_f64());
        if is_any_decoding() || images_done() != images {
            return;
        }
        let drawn = shown_at(phone.scene(), there);
        expect_alike(&played, &drawn, &format!("{when}, on its way"));
    }
}

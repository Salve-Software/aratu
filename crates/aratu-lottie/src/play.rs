//! Playback: starts, pauses and ends an animation, and has its pictures painted.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use aratu_ui::images::placer;
use aratu_ui::{
    Animation, Curve, ElementRef, End, Rect, Signal, animate, background, display_scale, effect,
    memo, prefers_reduced_motion, repeat, signal, spawn, untrack, window_size,
};

use crate::lottie::How;
use crate::pictures::{Look, Pictures, Shown};
use crate::player::Player;

// Painted on the UI thread, as that takes less time than a trip to another thread.
const FEW_PIXELS: f32 = 150_000.0;

#[derive(Clone)]
pub(crate) struct Painted(pub(crate) Arc<Pictures>);

impl PartialEq for Painted {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

pub(crate) struct Play {
    how: Rc<How>,
    player: Rc<Player>,
    time: Signal<f32>,
    ends: [f32; 2],
    stands_at: Signal<Option<f32>>,
    pub(crate) painted: Signal<Option<Painted>>,
    running: Cell<Option<Animation>>,
    is_over: Cell<bool>,
}

impl Play {
    pub(crate) fn new(
        how: &Rc<How>,
        player: &Rc<Player>,
        (time, ends): (Signal<f32>, [f32; 2]),
    ) -> Rc<Self> {
        Rc::new(Self {
            how: Rc::clone(how),
            player: Rc::clone(player),
            time,
            ends,
            stands_at: signal(None),
            painted: signal(None),
            running: Cell::new(None),
            is_over: Cell::new(false),
        })
    }

    pub(crate) fn begin_in_sight(self: &Rc<Self>, handle: ElementRef) {
        let is_in_sight = handle.in_sight(0.0);
        if !self.is_followed() {
            self.follow_wishes(is_in_sight);
            self.run_in_sight(is_in_sight);
        }
        self.paint_what_shows(is_in_sight, handle);
    }

    fn is_followed(&self) -> bool {
        self.how.progress.is_some()
    }

    fn seconds(&self) -> f32 {
        let [from, to] = self.ends;
        (to - from).abs() / self.player.parts.stage.movie.rate / self.how.speed.abs()
    }

    fn follow_wishes(self: &Rc<Self>, is_in_sight: Signal<bool>) {
        let can_move = self.seconds().is_finite() && self.seconds() > 0.0;
        let play = Rc::clone(self);
        let is_asked = memo(move || play.how.playing.as_ref().is_none_or(|playing| playing()));
        let stays = memo(move || prefers_reduced_motion() || !can_move);
        let play = Rc::clone(self);
        effect(move || {
            let (is_asked, stays) = (is_asked.get(), stays.get());
            untrack(|| play.obey(is_asked, stays));
        });
        let play = Rc::clone(self);
        effect(move || {
            let is_there = is_asked.get() && stays.get() && is_in_sight.get();
            if is_there && !play.how.is_looping && !play.is_over.replace(true) {
                untrack(|| play.tell_the_end());
            }
        });
    }

    fn obey(&self, is_asked: bool, stays: bool) {
        if stays && self.how.is_looping {
            self.stand(Some(self.player.parts.moment_to_stand_at()));
        } else if stays {
            self.stand(Some(self.ends[1]));
        } else if !is_asked {
            self.stand(Some(self.time.get_untracked()));
        } else {
            if self.is_over.replace(false) {
                self.time.set(self.ends[0]);
            }
            self.stand(None);
        }
    }

    fn stand(&self, at: Option<f32>) {
        if let Some(running) = self.running.get().filter(|_| at.is_some()) {
            running.pause();
        }
        if self.stands_at.get_untracked() != at {
            self.stands_at.set(at);
        }
    }

    fn tell_the_end(&self) {
        if let Some(mut on_end) = self.how.on_end.take() {
            on_end();
            self.how.on_end.set(Some(on_end));
        }
    }

    fn paint_what_shows(self: &Rc<Self>, is_in_sight: Signal<bool>, handle: ElementRef) {
        let play = Rc::clone(self);
        let points = memo(move || play.player.points());
        let play = Rc::clone(self);
        effect(move || {
            let Some(points) = points.get() else {
                return;
            };
            let is_far = handle.frame().is_some_and(is_far_from_the_window);
            if is_far && !is_in_sight.get() {
                return;
            }
            let look = Look {
                points_of_a_unit: points,
                density: display_scale(),
                colors: play.player.colors(),
            };
            let (time, parts) = (play.stands_at.get(), Arc::clone(&play.player.parts));
            let is_as = |painted: &Painted| painted.0.are(&look, time);
            let painted = play.painted;
            if painted.with_untracked(|painted| painted.as_ref().is_some_and(is_as)) {
                return;
            }
            if let Some(pictures) = parts.pictures_that_others_show(&look, time) {
                return painted.set(Some(Painted(pictures)));
            }
            let is_quick = look.pixels_to_paint(&parts, time.is_some()) <= FEW_PIXELS;
            let place = placer();
            let paint = move || {
                parts.share(match time {
                    Some(time) => look.paint_moment(&parts, time, place),
                    None => look.paint_sprites(&parts, place),
                })
            };
            if is_quick {
                painted.set(Some(Painted(paint())));
            } else {
                spawn(async move {
                    painted.set(Some(Painted(background(paint).await)));
                });
            }
        });
    }

    fn run_in_sight(self: &Rc<Self>, is_in_sight: Signal<bool>) {
        let play = Rc::clone(self);
        let can_run = memo(move || {
            let has_sprites = |painted: &Option<Painted>| {
                let shown = painted.as_ref().map(|Painted(pictures)| &pictures.shown);
                matches!(shown, Some(Shown::Sprites(_)))
            };
            let is_ready = play.painted.with(has_sprites);
            is_ready && play.stands_at.get().is_none() && is_in_sight.get()
        });
        let play = Rc::clone(self);
        effect(move || {
            let can_run = can_run.get();
            let running = play.running.get().filter(|running| running.is_running());
            match running {
                Some(running) if can_run => running.resume(),
                Some(running) => running.pause(),
                None if can_run => untrack(|| play.begin()),
                None => {}
            }
        });
    }

    fn begin(self: &Rc<Self>) {
        let ([_, end], seconds) = (self.ends, self.seconds());
        let running = if self.how.is_looping {
            repeat(self.time, end, seconds)
        } else {
            let play = Rc::clone(self);
            let running = animate(self.time, end, (seconds, Curve::LINEAR));
            running.on_end(move |how| {
                if how == End::Finished {
                    play.is_over.set(true);
                    play.stand(Some(end));
                    play.tell_the_end();
                }
            })
        };
        self.running.set(Some(running.essential()));
    }
}

fn is_far_from_the_window(frame: Rect) -> bool {
    let [width, height] = untrack(window_size);
    frame.x > 2.0 * width
        || frame.y > 2.0 * height
        || frame.x + frame.w < -width
        || frame.y + frame.h < -height
}

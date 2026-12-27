//! When each frame begins, and the moves of the fingers that go with it.

use std::time::Instant;

use aratu_android::{Choreographer, Refresh};

use super::Runner;
use crate::frame_pacer::{Begin, Deadlines, Following, FramePacer, FrameTimes};
use crate::{App, Input, Pointer, TracePoint};

pub(super) fn deadlines_of(refresh: &Refresh) -> Option<Deadlines> {
    let deadlines = refresh.deadlines?;
    Some(Deadlines {
        next: deadlines.next,
        period: deadlines.period,
        shown_after: deadlines.shown_after,
    })
}

pub(super) struct Frames {
    clock: Choreographer,
    begin: Option<Begin>,
    is_wanted: bool,
    pacer: FramePacer,
}

impl Frames {
    pub(super) fn new(clock: Choreographer) -> Self {
        Self {
            clock,
            begin: None,
            is_wanted: false,
            pacer: FramePacer::default(),
        }
    }

    pub(super) fn take_wanted(&mut self) -> bool {
        std::mem::take(&mut self.is_wanted)
    }

    pub(super) fn began(&mut self, now: Instant) -> Instant {
        self.pacer.frame_began(now)
    }

    pub(super) fn next_at(&self) -> Option<Instant> {
        match self.begin? {
            Begin::Now => Some(Instant::now()),
            Begin::Late(frame) => Some(frame.begins),
            Begin::WithRefresh => None,
        }
    }
}

impl<A: App> Runner<A> {
    pub(super) fn request_frame(&mut self) {
        self.frames.is_wanted = true;
        self.plan_frame();
        if self.place.window.is_some() {
            let begins = match self.frames.begin {
                Some(Begin::Late(frame)) => Some(frame.begins),
                _ => None,
            };
            self.painter.announce_frame(begins);
        }
    }

    pub(super) fn request_next_frame(&mut self) {
        self.painter.keep_rate_high();
        self.request_frame();
    }

    fn plan_frame(&mut self) {
        if matches!(self.frames.begin, Some(Begin::Now | Begin::Late(_))) {
            return;
        }
        if let Some(frame) = self.painter.take_timed_frame() {
            let pacer = &mut self.frames.pacer;
            pacer.frame_ready(frame.began, frame.ready, frame.is_queued);
        }
        let begin = self.next_beginning(Instant::now());
        if begin == Begin::WithRefresh || self.following() != Following::Nothing {
            self.frames.clock.request();
        }
        self.frames.begin = Some(begin);
    }

    fn begin_sooner_if_the_display_got_faster(&mut self, now: Instant) {
        let Some(Begin::Late(planned)) = self.frames.begin else {
            return;
        };
        let begin = self.next_beginning(now);
        if matches!(begin, Begin::Late(frame) if frame.begins < planned.begins) {
            self.frames.begin = Some(begin);
        }
    }

    // A GPU goes on with a frame while the next one is made, and to be late they would have to wait
    // for one another.
    fn following(&self) -> Following {
        if self.trails.is_any_followed_closely() {
            Following::Closely
        } else if self.trails.is_behind() && !self.painter.draws_with_gpu() {
            Following::Evenly
        } else {
            Following::Nothing
        }
    }

    fn next_beginning(&self, now: Instant) -> Begin {
        if self.place.window.is_none() || self.keyboard.is_moving() {
            return Begin::WithRefresh;
        }
        self.frames.pacer.next_frame(now, self.following())
    }

    pub(super) fn begin_frame_if_due(&mut self) {
        let refresh = self.frames.clock.take_refresh();
        let now = Instant::now();
        if let Some(refresh) = &refresh {
            self.painter.heard(refresh);
            self.frames.pacer.set_deadlines(deadlines_of(refresh), now);
            self.begin_sooner_if_the_display_got_faster(now);
        }
        let Some(times) = self.times_if_due(refresh, now) else {
            return;
        };
        self.frames.begin = Some(Begin::Now);
        self.session.set_seen_at(times.seen);
        self.give_moves(times.fingers);
        self.frames.begin = None;
        if self.frames.take_wanted() {
            self.draw_for_refresh(times.tick);
        }
        if self.trails.is_behind() {
            self.plan_frame();
        }
    }

    fn times_if_due(&mut self, refresh: Option<Refresh>, now: Instant) -> Option<FrameTimes> {
        let begins_alone = matches!(self.frames.begin, Some(Begin::Now | Begin::Late(_)));
        if self.keyboard.is_moving() && begins_alone {
            self.frames.begin = Some(Begin::WithRefresh);
            self.frames.clock.request();
        }
        match self.frames.begin? {
            Begin::Now => Some(self.frames.pacer.begin_with(now, now)),
            Begin::Late(frame) => {
                (frame.begins <= now).then(|| self.frames.pacer.begin_late(frame, now))
            }
            Begin::WithRefresh => {
                let refresh = refresh?;
                let begin = self.next_beginning(now);
                if matches!(begin, Begin::Late(_)) {
                    self.frames.begin = Some(begin);
                    return None;
                }
                Some(self.frames.pacer.begin_with(refresh.time, now))
            }
        }
    }

    pub(super) fn finger_down(&mut self, pointer: Pointer, point: TracePoint) {
        let [x, y] = point.at;
        self.trails.begin(pointer, point);
        self.dispatch_touch(Input::Down { x, y, pointer }, point.time);
        if let Some(followed) = self.session.take_followed() {
            self.trails.follow_closely(followed);
        }
    }

    pub(super) fn finger_moved(&mut self, pointer: Pointer, point: TracePoint) {
        self.trails.add(pointer, point);
        self.plan_frame();
    }

    pub(super) fn finger_up(&mut self, pointer: Pointer, point: TracePoint) {
        self.give_paths();
        if let Some(last) = self.trails.lift(pointer) {
            let [x, y] = last.at;
            self.dispatch_touch(Input::Move { x, y, pointer }, last.time);
        }
        let [x, y] = point.at;
        self.dispatch_touch(Input::Up { x, y, pointer }, point.time);
    }

    pub(super) fn touches_cancelled(&mut self, time: Instant) {
        self.trails.clear();
        self.dispatch_touch(Input::Cancel, time);
    }

    fn give_moves(&mut self, time: Instant) {
        self.give_paths();
        while let Some((pointer, place)) = self.trails.next_move(time) {
            let [x, y] = place.at;
            self.dispatch_touch(Input::Move { x, y, pointer }, place.time);
        }
    }

    fn give_paths(&mut self) {
        while let Some((pointer, path)) = self.trails.next_path() {
            if let Some(view) = self.current_view()
                && self.session.trace(view, pointer, &path)
            {
                self.request_frame();
            }
            self.trails.recycle(path);
            self.apply_requests();
        }
    }
}

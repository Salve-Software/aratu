//! When each frame begins, and the moves of the fingers that go with it.

use std::time::{Duration, Instant};

use aratu_android::Refresh;

use super::Runner;
use crate::frame_pacer::{Begin, Deadlines, Following, FrameTimes};
use crate::{App, Input, Pointer, TracePoint};

// The loop waits for whole milliseconds, and a frame begins early rather than late.
const SHORTEST_WAIT: Duration = Duration::from_millis(1);

pub(super) fn deadlines_of(refresh: &Refresh) -> Option<Deadlines> {
    let deadlines = refresh.deadlines?;
    Some(Deadlines {
        next: deadlines.next,
        period: deadlines.period,
    })
}

impl<A: App> Runner<A> {
    pub(super) fn request_frame(&mut self) {
        self.is_frame_wanted = true;
        self.plan_frame();
        if self.window.is_some() {
            let begins = match self.begin {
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
        if matches!(self.begin, Some(Begin::Now | Begin::Late(_))) {
            return;
        }
        if let Some(frame) = self.painter.take_timed_frame() {
            (self.pacer).frame_ready(frame.began, frame.ready, frame.is_queued);
        }
        let begin = self.next_beginning(Instant::now());
        if begin == Begin::WithRefresh || self.following() != Following::Nothing {
            self.clock.request();
        }
        self.begin = Some(begin);
    }

    fn begin_sooner_if_the_display_got_faster(&mut self, now: Instant) {
        let Some(Begin::Late(planned)) = self.begin else {
            return;
        };
        let begin = self.next_beginning(now);
        if matches!(begin, Begin::Late(frame) if frame.begins < planned.begins) {
            self.begin = Some(begin);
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
        if self.window.is_none() || self.keyboard.is_some() {
            return Begin::WithRefresh;
        }
        self.pacer.next_frame(now, self.following())
    }

    pub(super) fn time_until_frame(&self) -> Option<Duration> {
        match self.begin? {
            Begin::Now => Some(Duration::ZERO),
            Begin::Late(frame) => Some(frame.begins.saturating_duration_since(Instant::now())),
            Begin::WithRefresh => None,
        }
    }

    pub(super) fn begin_frame_if_due(&mut self) {
        let refresh = self.clock.take_refresh();
        let now = Instant::now();
        if let Some(refresh) = &refresh {
            self.painter.heard(refresh);
            self.pacer.set_deadlines(deadlines_of(refresh), now);
            self.begin_sooner_if_the_display_got_faster(now);
        }
        let Some(times) = self.times_if_due(refresh, now) else {
            return;
        };
        self.begin = Some(Begin::Now);
        self.give_moves(times.fingers);
        self.begin = None;
        if std::mem::take(&mut self.is_frame_wanted) {
            self.draw_for_refresh(times.tick);
        }
        if self.trails.is_behind() {
            self.plan_frame();
        }
    }

    fn times_if_due(&mut self, refresh: Option<Refresh>, now: Instant) -> Option<FrameTimes> {
        let begins_alone = matches!(self.begin, Some(Begin::Now | Begin::Late(_)));
        if self.keyboard.is_some() && begins_alone {
            self.begin = Some(Begin::WithRefresh);
            self.clock.request();
        }
        match self.begin? {
            Begin::Now => Some(FrameTimes::of_refresh(now)),
            Begin::Late(frame) => {
                let is_due = frame.begins < now + SHORTEST_WAIT;
                is_due.then(|| self.pacer.begin_late(frame, now))
            }
            Begin::WithRefresh => {
                let refresh = refresh?;
                let begin = self.next_beginning(now);
                if matches!(begin, Begin::Late(_)) {
                    self.begin = Some(begin);
                    return None;
                }
                Some(FrameTimes::of_refresh(refresh.time))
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

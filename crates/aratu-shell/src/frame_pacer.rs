//! When frames begin.
//!
//! The compositor collects frames at a fixed point of each refresh, their deadline. A frame that
//! follows a finger begins as late as it can and still be ready by then, so that it has the newest
//! points. How long it takes is known from the frames before it, counted from when they were planned
//! to begin, for a thread may wake up late.
//!
//! What is drawn after a finger is followed closely: a frame that is late now and then is better than
//! all of them having older points. What is dragged is followed evenly: it has to move in every
//! refresh, and as much as the finger did.

use std::time::{Duration, Instant};

const RESTED_AFTER: Duration = Duration::from_millis(40);
const MARGIN: Duration = Duration::from_millis(1);
const FIRST_GUESS: Duration = Duration::from_millis(3);
const KNOWN_FOR: Duration = Duration::from_millis(100);
const FRAMES_REMEMBERED: usize = 32;
const FRAMES_TO_BE_SURE: usize = 4;
const FINGERS_BEFORE_REFRESH: Duration = Duration::from_millis(5);
// Some 5 ms before such a frame begins, too.
const FINGERS_BEFORE_DEADLINE: Duration = Duration::from_micros(7_500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Begin {
    Now,
    WithRefresh,
    Late(LateFrame),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Following {
    Nothing,
    Closely,
    Evenly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LateFrame {
    pub(crate) begins: Instant,
    deadline: Instant,
    period: Duration,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Deadlines {
    pub(crate) next: Instant,
    pub(crate) period: Duration,
    pub(crate) shown_after: Duration,
}

impl Deadlines {
    pub(crate) fn first_after(self, time: Instant) -> Instant {
        let periods = |time: Duration| {
            let count = time.as_nanos() / self.period.as_nanos().max(1);
            u32::try_from(count).unwrap_or(u32::MAX)
        };
        match self.next.checked_duration_since(time) {
            Some(left) if !left.is_zero() => {
                let earlier = self.period * periods(left.saturating_sub(Duration::from_nanos(1)));
                self.next.checked_sub(earlier).unwrap_or(self.next)
            }
            _ => self.next + self.period * (periods(time - self.next) + 1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameTimes {
    pub(crate) tick: Instant,
    pub(crate) fingers: Instant,
    pub(crate) seen: Option<Instant>,
}

impl FrameTimes {
    fn of_refresh(refresh: Instant, seen: Option<Instant>) -> Self {
        let fingers = refresh.checked_sub(FINGERS_BEFORE_REFRESH);
        Self {
            tick: refresh,
            fingers: fingers.unwrap_or(refresh),
            seen,
        }
    }

    fn before(deadline: Instant, period: Duration, seen: Option<Instant>) -> Self {
        let before = |by| deadline.checked_sub(by).unwrap_or(deadline);
        Self {
            tick: before(period),
            fingers: before(FINGERS_BEFORE_DEADLINE),
            seen,
        }
    }
}

#[derive(Debug, Default)]
struct Costs {
    last: [Duration; FRAMES_REMEMBERED],
    count: usize,
}

impl Costs {
    fn add(&mut self, cost: Duration) {
        self.last[self.count % FRAMES_REMEMBERED] = cost;
        self.count += 1;
    }

    fn expected(&self, following: Following) -> Duration {
        let mut known = self.last;
        known.sort_unstable();
        let [.., second, longest] = known;
        match following {
            _ if self.count < FRAMES_TO_BE_SURE => longest.max(FIRST_GUESS),
            Following::Closely => second,
            Following::Evenly | Following::Nothing => longest,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct FramePacer {
    deadlines: Option<Deadlines>,
    heard: Option<Instant>,
    began: Option<Instant>,
    planned: Option<Instant>,
    collected: Option<Instant>,
    costs: Costs,
}

impl FramePacer {
    pub(crate) fn set_deadlines(&mut self, deadlines: Option<Deadlines>, now: Instant) {
        self.deadlines = deadlines;
        self.heard = Some(now);
    }

    fn deadlines_at(&self, now: Instant) -> Option<Deadlines> {
        let age = now.saturating_duration_since(self.heard?);
        self.deadlines.filter(|_| age <= KNOWN_FOR)
    }

    fn deadline_of_frame(&self, now: Instant) -> Option<Instant> {
        let deadlines = self.deadlines_at(now)?;
        Some(deadlines.first_after(now + self.costs.expected(Following::Nothing)))
    }

    fn seen(&self, deadline: Option<Instant>) -> Option<Instant> {
        Some(deadline? + self.deadlines?.shown_after)
    }

    pub(crate) fn begin_with(&self, refresh: Instant, now: Instant) -> FrameTimes {
        FrameTimes::of_refresh(refresh, self.seen(self.deadline_of_frame(now)))
    }

    pub(crate) fn begin_late(&mut self, frame: LateFrame, now: Instant) -> FrameTimes {
        let LateFrame {
            deadline, period, ..
        } = frame;
        let next = || self.deadline_of_frame(now).unwrap_or(deadline + period);
        let deadline = if now < deadline { deadline } else { next() };
        self.collected = Some(deadline);
        self.planned = Some(frame.begins);
        FrameTimes::before(deadline, period, self.seen(Some(deadline)))
    }

    pub(crate) fn frame_began(&mut self, now: Instant) -> Instant {
        let began = self.planned.take().map_or(now, |planned| planned.min(now));
        self.began = Some(began);
        if self.collected.is_none_or(|collected| collected <= now) {
            self.collected = self.deadline_of_frame(now);
        }
        began
    }

    // In a queue, a frame that missed its deadline takes the next. Without one, the frame after it is
    // collected along with it.
    pub(crate) fn frame_ready(&mut self, began: Instant, ready: Instant, is_queued: bool) {
        let longest = self.deadlines.map_or(FIRST_GUESS, |known| known.period);
        let cost = ready.saturating_duration_since(began).min(longest);
        self.costs.add(cost);
        if is_queued && self.began == Some(began) {
            let deadlines = self.deadlines_at(ready);
            self.collected = deadlines.map(|known| known.first_after(ready));
        }
    }

    fn has_rested(&self, now: Instant) -> bool {
        let since = |began| now.saturating_duration_since(began);
        self.began.is_none_or(|began| since(began) > RESTED_AFTER)
    }

    pub(crate) fn next_frame(&self, now: Instant, following: Following) -> Begin {
        if self.has_rested(now) {
            return Begin::Now;
        }
        let late = self.late_frame(now, following);
        late.map_or(Begin::WithRefresh, Begin::Late)
    }

    // Long frames begin with the refresh, so that two threads can work on two of them.
    fn late_frame(&self, now: Instant, following: Following) -> Option<LateFrame> {
        let deadlines = self.deadlines_at(now)?;
        let cost = self.costs.expected(following);
        if following == Following::Nothing || cost + MARGIN > deadlines.period * 3 / 4 {
            return None;
        }
        let ready = now + cost;
        let free = self.collected.map(|last| last + deadlines.period / 2);
        let deadline = deadlines.first_after(free.map_or(ready, |free| free.max(ready)));
        Some(LateFrame {
            begins: now.max(deadline.checked_sub(cost + MARGIN)?),
            deadline,
            period: deadlines.period,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD: Duration = Duration::from_micros(8_333);
    const SHOWN_AFTER: Duration = Duration::from_micros(9_100);

    fn micros(micros: u64) -> Duration {
        Duration::from_micros(micros)
    }

    struct Display {
        start: Instant,
        pacer: FramePacer,
    }

    impl Display {
        fn new() -> Self {
            let start = Instant::now() + Duration::from_secs(1);
            let mut display = Self {
                start,
                pacer: FramePacer::default(),
            };
            display.refreshes(start);
            display
        }

        fn refreshes(&mut self, now: Instant) {
            let deadlines = Deadlines {
                next: self.start,
                period: PERIOD,
                shown_after: SHOWN_AFTER,
            };
            self.pacer.set_deadlines(Some(deadlines), now);
        }

        fn draws(&mut self, at: Duration, took: Duration) {
            self.draws_into(false, at, took);
        }

        fn draws_into(&mut self, queue: bool, at: Duration, took: Duration) {
            let began = self.start + at;
            self.refreshes(began);
            let counted_from = self.pacer.frame_began(began);
            (self.pacer).frame_ready(counted_from, began + took, queue);
        }

        fn late_frame(&self, now: Duration) -> LateFrame {
            self.late_frame_that_follows(Following::Closely, now)
        }

        fn late_frame_that_follows(&self, following: Following, now: Duration) -> LateFrame {
            match self.pacer.next_frame(self.start + now, following) {
                Begin::Late(frame) => frame,
                other => panic!("the frame begins {other:?}"),
            }
        }

        fn begins(&self, now: Duration) -> Duration {
            self.late_frame(now).begins - self.start
        }
    }

    #[test]
    fn the_first_deadline_after_a_moment_is_found_on_both_sides_of_the_known_one() {
        let start = Instant::now();
        let deadline = |count: u32| start + PERIOD * count;
        let deadlines = Deadlines {
            next: deadline(3),
            period: PERIOD,
            shown_after: SHOWN_AFTER,
        };
        for count in 0..6 {
            for later in [0, 1, 4_000_000, 8_332_999] {
                let time = deadline(count) + Duration::from_nanos(later);
                assert_eq!(deadlines.first_after(time), deadline(count + 1));
            }
        }
    }

    #[test]
    fn a_frame_shows_the_fingers_as_they_were_a_moment_before_its_refresh() {
        let refresh = Instant::now() + Duration::from_secs(1);
        let times = FramePacer::default().begin_with(refresh, refresh);
        assert_eq!(times.tick, refresh);
        assert_eq!(refresh - times.fingers, FINGERS_BEFORE_REFRESH);
        assert_eq!(times.seen, None, "nobody tells");
    }

    #[test]
    fn a_frame_after_a_rest_begins_now() {
        let mut display = Display::new();
        let later = display.start + Duration::from_millis(41);
        let next = |display: &Display, following| display.pacer.next_frame(later, following);
        assert_eq!(next(&display, Following::Nothing), Begin::Now);
        display.draws(micros(0), micros(500));
        assert_eq!(next(&display, Following::Closely), Begin::Now);
    }

    #[test]
    fn frames_that_follow_one_another_begin_with_the_refresh() {
        let mut display = Display::new();
        display.draws(micros(0), micros(500));
        let soon = display.start + micros(9_000);
        let next = |display: &Display, following| display.pacer.next_frame(soon, following);
        assert_eq!(next(&display, Following::Nothing), Begin::WithRefresh);
        display.pacer.set_deadlines(None, soon);
        assert_eq!(next(&display, Following::Closely), Begin::WithRefresh);
    }

    #[test]
    fn deadlines_heard_of_long_ago_count_no_more() {
        let mut display = Display::new();
        display.draws(micros(0), micros(500));
        let later = display.start + micros(110_000);
        display.pacer.frame_began(later);
        let next = (display.pacer).next_frame(later + micros(1_000), Following::Closely);
        assert_eq!(next, Begin::WithRefresh);
    }

    #[test]
    fn a_frame_that_follows_a_finger_is_ready_a_moment_before_it_is_collected() {
        let mut display = Display::new();
        for frame in 0..40 {
            display.draws(PERIOD * frame, micros(500));
        }
        let last = PERIOD * 39;
        let begins = display.begins(last + micros(600));
        let ready = begins + micros(500);
        let left = (last + PERIOD * 2).saturating_sub(ready);
        assert!(left >= MARGIN && left < MARGIN + micros(100), "{left:?}");
    }

    #[test]
    fn one_frame_begins_for_each_deadline() {
        let mut display = Display::new();
        display.draws(micros(0), micros(500));
        let first = display.begins(micros(1_000));
        assert!(first > PERIOD && first < PERIOD * 2);
        display.draws(first, micros(500));
        let second = display.begins(first + micros(600));
        assert!(second > PERIOD * 2 && second < PERIOD * 3);
    }

    #[test]
    fn a_frame_that_missed_its_deadline_takes_the_next_only_if_there_is_a_queue() {
        for (queue, collected) in [(false, 5), (true, 6)] {
            let mut display = Display::new();
            for frame in 0..4 {
                display.draws_into(queue, PERIOD * frame, micros(500));
            }
            let late = display.late_frame(PERIOD * 3 + micros(600));
            let began = late.begins - display.start;
            display.pacer.begin_late(late, late.begins);
            display.draws_into(queue, began, micros(3_000));
            let next = display.late_frame(began + micros(3_100));
            assert_eq!(next.deadline, display.start + PERIOD * (collected + 1));
        }
    }

    #[test]
    fn a_frame_that_begins_a_little_late_is_still_for_its_deadline() {
        let mut display = Display::new();
        for frame in 0..4 {
            display.draws(PERIOD * frame, micros(500));
        }
        let mut deadlines = Vec::new();
        for frame in 4..12 {
            let now = display.start + PERIOD * frame;
            display.refreshes(now);
            let late = display.late_frame(PERIOD * frame + micros(100));
            let began = late.deadline.checked_sub(micros(300)).unwrap();
            display.pacer.begin_late(late, began);
            display.pacer.frame_began(began);
            deadlines.push(late.deadline);
        }
        let is_next = |two: &[Instant]| two[1] - two[0] == PERIOD;
        assert!(deadlines.windows(2).all(is_next));
    }

    #[test]
    fn a_frame_with_nothing_to_draw_does_not_begin_again_for_the_same_deadline() {
        let mut display = Display::new();
        for frame in 0..4 {
            display.draws(PERIOD * frame, micros(500));
        }
        let late = display.late_frame(PERIOD * 3 + micros(600));
        display.pacer.begin_late(late, late.begins);
        let next = display.late_frame(late.begins - display.start);
        assert_eq!(next.deadline, late.deadline + PERIOD);
    }

    #[test]
    fn a_frame_is_seen_as_long_after_its_deadline_as_the_system_says() {
        let mut display = Display::new();
        display.draws(micros(0), micros(500));
        let late = display.late_frame(micros(600));
        let times = display.pacer.begin_late(late, late.begins);
        assert_eq!(times.seen, Some(late.deadline + SHOWN_AFTER));
        let now = display.start + PERIOD + micros(100);
        let times = display.pacer.begin_with(now, now);
        let deadline = display.start + PERIOD * 2;
        assert_eq!(times.seen, Some(deadline + SHOWN_AFTER));
    }

    // Returns how long before its deadline each frame begins.
    fn leads(following: Following, cost_of: impl Fn(u32) -> u64) -> Vec<Duration> {
        let mut display = Display::new();
        let lead = |frame: u32| {
            let at = PERIOD * (2 * frame);
            display.draws(at, micros(cost_of(frame)));
            let late = display.late_frame_that_follows(following, at + micros(4_100));
            late.deadline - late.begins
        };
        (0..60).map(lead).collect()
    }

    #[test]
    fn what_is_drawn_after_a_finger_plans_for_a_cost_only_if_it_comes_back() {
        let once = |frame| if frame == 20 { 3_000 } else { 500 };
        let of_ink = leads(Following::Closely, once);
        assert!(of_ink[10..].iter().all(|lead| *lead == micros(1_500)));
        let often = |frame| if frame % 12 == 10 { 3_000 } else { 500 };
        let of_ink = leads(Following::Closely, often);
        assert_eq!(of_ink[21], micros(1_500));
        assert!(of_ink[22..].iter().all(|lead| *lead == micros(4_000)));
    }

    #[test]
    fn what_is_dragged_plans_for_the_longest_frame_of_the_last_ones() {
        let once = |frame| if frame == 20 { 3_000 } else { 500 };
        let of_drag = leads(Following::Evenly, once);
        assert_eq!(of_drag[19], micros(1_500));
        assert!(of_drag[20..52].iter().all(|lead| *lead == micros(4_000)));
        assert_eq!(of_drag[52], micros(1_500));
    }

    #[test]
    fn a_thread_that_wakes_up_late_is_planned_for() {
        let mut display = Display::new();
        display.draws(micros(0), micros(500));
        for frame in 1..8 {
            display.refreshes(display.start + PERIOD * frame);
            let late = display.late_frame(PERIOD * frame);
            let now = late.begins + micros(900);
            display.pacer.begin_late(late, now);
            let counted_from = display.pacer.frame_began(now);
            assert_eq!(counted_from, late.begins);
            (display.pacer).frame_ready(counted_from, now + micros(500), false);
        }
        let late = display.late_frame(PERIOD * 8);
        assert_eq!(late.deadline - late.begins, micros(1_400) + MARGIN);
    }

    #[test]
    fn frames_that_take_long_begin_with_the_refresh() {
        let mut display = Display::new();
        for frame in 0..6 {
            display.draws(PERIOD * frame, micros(5_500));
        }
        let soon = display.start + PERIOD * 5 + micros(5_600);
        let next = display.pacer.next_frame(soon, Following::Closely);
        assert_eq!(next, Begin::WithRefresh);
    }

    #[test]
    fn what_late_frames_show_is_as_far_apart_as_the_refreshes() {
        let mut display = Display::new();
        for frame in 0..6 {
            display.draws(PERIOD * frame, micros(500));
        }
        let mut times = Vec::new();
        for (frame, after) in (6..).zip([0, 900, 200, 1_400]) {
            display.refreshes(display.start + PERIOD * frame);
            let late = display.late_frame(PERIOD * frame + micros(50));
            let now = late.begins + micros(after);
            let shown = display.pacer.begin_late(late, now);
            assert_eq!(late.deadline - shown.fingers, FINGERS_BEFORE_DEADLINE);
            times.push(shown);
        }
        for two in times.windows(2) {
            assert_eq!(two[1].tick - two[0].tick, PERIOD);
            assert_eq!(two[1].fingers - two[0].fingers, PERIOD);
        }
    }
}

//! When frames begin.
//!
//! The compositor collects frames at a fixed point of each refresh. A frame that follows a finger
//! closely begins as late as it can and still be ready by then, so that it has the newest points.

use std::time::{Duration, Instant};

const RESTED_AFTER: Duration = Duration::from_millis(40);
const MARGIN: Duration = Duration::from_millis(1);
const FIRST_GUESS: Duration = Duration::from_millis(3);
const FORGETTING: u32 = 8;
const KNOWN_FOR: Duration = Duration::from_millis(500);
const RENEWED_AFTER: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Begin {
    Now,
    At(Instant),
    WithRefresh,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Deadlines {
    pub(crate) next: Instant,
    pub(crate) period: Duration,
}

impl Deadlines {
    fn first_after(self, time: Instant) -> Instant {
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

#[derive(Debug)]
pub(crate) struct FramePacer {
    deadlines: Option<Deadlines>,
    heard: Option<Instant>,
    began: Option<Instant>,
    collected: Option<Instant>,
    cost: Duration,
}

impl Default for FramePacer {
    fn default() -> Self {
        Self {
            deadlines: None,
            heard: None,
            began: None,
            collected: None,
            cost: FIRST_GUESS,
        }
    }
}

impl FramePacer {
    pub(crate) fn set_deadlines(&mut self, deadlines: Option<Deadlines>, now: Instant) {
        self.deadlines = deadlines;
        self.heard = Some(now);
    }

    pub(crate) fn needs_refresh(&self, now: Instant) -> bool {
        self.heard_before(now, RENEWED_AFTER)
    }

    fn heard_before(&self, now: Instant, time: Duration) -> bool {
        let age = |heard| now.saturating_duration_since(heard);
        self.heard.is_none_or(|heard| age(heard) > time)
    }

    fn deadlines_at(&self, now: Instant) -> Option<Deadlines> {
        let is_known = !self.heard_before(now, KNOWN_FOR);
        self.deadlines.filter(|_| is_known)
    }

    pub(crate) fn frame_began(&mut self, now: Instant) {
        self.began = Some(now);
        let deadlines = self.deadlines_at(now);
        self.collected = deadlines.map(|known| known.first_after(now + self.cost));
    }

    pub(crate) fn frame_ready(&mut self, began: Instant, ready: Instant) {
        let longest = self.deadlines.map_or(FIRST_GUESS, |known| known.period);
        let cost = ready.saturating_duration_since(began).min(longest);
        let forgotten = self.cost.saturating_sub(cost) / FORGETTING;
        self.cost = cost.max(self.cost.saturating_sub(forgotten));
        if self.began == Some(began) {
            let deadlines = self.deadlines_at(ready);
            self.collected = deadlines.map(|known| known.first_after(ready));
        }
    }

    fn has_rested(&self, now: Instant) -> bool {
        let since = |began| now.saturating_duration_since(began);
        self.began.is_none_or(|began| since(began) > RESTED_AFTER)
    }

    pub(crate) fn next_frame(&self, now: Instant, follows_closely: bool) -> Begin {
        if self.has_rested(now) {
            return Begin::Now;
        }
        let latest = self.latest_beginning(now).filter(|_| follows_closely);
        latest.map_or(Begin::WithRefresh, Begin::At)
    }

    fn latest_beginning(&self, now: Instant) -> Option<Instant> {
        let deadlines = self.deadlines_at(now)?;
        let ready = now + self.cost;
        let free = self.collected.map(|last| last + deadlines.period / 2);
        let collected = deadlines.first_after(free.map_or(ready, |free| free.max(ready)));
        Some(now.max(collected.checked_sub(self.cost + MARGIN)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD: Duration = Duration::from_micros(8_333);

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
            };
            self.pacer.set_deadlines(Some(deadlines), now);
        }

        fn draws(&mut self, at: Duration, took: Duration) {
            let began = self.start + at;
            self.refreshes(began);
            self.pacer.frame_began(began);
            self.pacer.frame_ready(began, began + took);
        }

        fn begins(&self, now: Duration) -> Duration {
            match self.pacer.next_frame(self.start + now, true) {
                Begin::At(at) => at - self.start,
                other => panic!("the frame begins {other:?}"),
            }
        }
    }

    #[test]
    fn the_first_deadline_after_a_moment_is_found_on_both_sides_of_the_known_one() {
        let start = Instant::now();
        let deadline = |count: u32| start + PERIOD * count;
        let deadlines = Deadlines {
            next: deadline(3),
            period: PERIOD,
        };
        for count in 0..6 {
            for later in [0, 1, 4_000_000, 8_332_999] {
                let time = deadline(count) + Duration::from_nanos(later);
                assert_eq!(deadlines.first_after(time), deadline(count + 1));
            }
        }
    }

    #[test]
    fn a_frame_after_a_rest_begins_now() {
        let mut display = Display::new();
        let later = display.start + Duration::from_millis(41);
        assert_eq!(display.pacer.next_frame(later, false), Begin::Now);
        display.draws(micros(0), micros(500));
        assert_eq!(display.pacer.next_frame(later, true), Begin::Now);
    }

    #[test]
    fn frames_that_follow_one_another_begin_with_the_refresh() {
        let mut display = Display::new();
        display.draws(micros(0), micros(500));
        let soon = display.start + micros(9_000);
        assert_eq!(display.pacer.next_frame(soon, false), Begin::WithRefresh);
        display.pacer.set_deadlines(None, soon);
        assert_eq!(display.pacer.next_frame(soon, true), Begin::WithRefresh);
    }

    #[test]
    fn deadlines_heard_of_long_ago_count_no_more() {
        let mut display = Display::new();
        display.draws(micros(0), micros(500));
        assert!(!display.pacer.needs_refresh(display.start + micros(90_000)));
        assert!(display.pacer.needs_refresh(display.start + micros(110_000)));
        display.refreshes(display.start);
        let later = display.start + micros(510_000);
        display.pacer.frame_began(later);
        let soon = later + micros(1_000);
        assert_eq!(display.pacer.next_frame(soon, true), Begin::WithRefresh);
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
    fn a_frame_that_was_late_leaves_the_next_deadline_free_for_itself() {
        let mut display = Display::new();
        display.draws(micros(0), micros(500));
        let began = display.begins(micros(1_000));
        display.draws(began, micros(6_000));
        let next = display.begins(began + micros(6_100));
        assert!(next > PERIOD * 3 && next < PERIOD * 4, "{next:?}");
    }

    #[test]
    fn a_long_frame_makes_the_next_ones_begin_earlier_for_a_while() {
        let mut display = Display::new();
        let mut leads = Vec::new();
        for frame in 0..60 {
            let took = if frame == 20 { 4_000 } else { 500 };
            let at = PERIOD * (2 * frame);
            display.draws(at, micros(took));
            let begins = display.begins(at + micros(4_100));
            leads.push((at + PERIOD * 2).saturating_sub(begins));
        }
        assert!(leads[19] < micros(1_800), "{:?}", leads[19]);
        assert!(leads[20] > micros(4_900), "{:?}", leads[20]);
        assert!(leads[59] < micros(1_800), "{:?}", leads[59]);
    }
}

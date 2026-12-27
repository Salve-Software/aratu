//! The numbers that Android gives to the times when it collects frames. With the one that a frame is
//! for, its tools tell a frame that came late from one that another layer held.
//!
//! The compositor holds a frame until the time that it is for, so one that is ready for an earlier
//! time than those with a number goes without, and is seen a refresh sooner.

use std::time::{Duration, Instant};

use crate::frame_pacer::Deadlines;

const REMEMBERED: usize = 12;
const SAME_TIME: Duration = Duration::from_millis(1);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Timeline {
    pub(crate) number: i64,
    pub(crate) deadline: Instant,
}

#[derive(Debug, Default)]
pub(crate) struct Timelines {
    deadlines: Option<Deadlines>,
    known: [Option<Timeline>; REMEMBERED],
    next: usize,
}

fn is_same_time(one: Instant, other: Instant) -> bool {
    let apart = one.max(other) - one.min(other);
    apart < SAME_TIME
}

impl Timelines {
    pub(crate) fn heard(
        &mut self,
        deadlines: Deadlines,
        timelines: impl Iterator<Item = Timeline>,
    ) {
        self.deadlines = Some(deadlines);
        for timeline in timelines {
            self.known[self.next] = Some(timeline);
            self.next = (self.next + 1) % REMEMBERED;
        }
    }

    pub(crate) fn number_at(&self, now: Instant) -> Option<i64> {
        let due = self.deadlines?.first_after(now);
        let (older, newer) = self.known.split_at(self.next);
        let mut newest_first = newer.iter().chain(older).rev().flatten();
        let timeline = newest_first.find(|timeline| is_same_time(timeline.deadline, due))?;
        Some(timeline.number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD: Duration = Duration::from_micros(8_333);

    // At each refresh the system tells the next three deadlines, the first of them after two more.
    fn hear(timelines: &mut Timelines, start: Instant, refresh: u32) {
        let deadline = |at: u32| start + PERIOD * (refresh + at) + PERIOD / 2;
        let deadlines = Deadlines {
            next: deadline(2),
            period: PERIOD,
            shown_after: PERIOD,
        };
        let numbered = (0..3).map(|at| Timeline {
            number: i64::from(10 * refresh + at),
            deadline: deadline(2 + at),
        });
        timelines.heard(deadlines, numbered);
    }

    #[test]
    fn a_frame_gets_the_number_of_the_next_time_that_frames_are_collected() {
        let (start, mut timelines) = (Instant::now(), Timelines::default());
        assert_eq!(timelines.number_at(start), None);
        for refresh in 0..5 {
            hear(&mut timelines, start, refresh);
        }
        let after = |periods: f32| start + PERIOD.mul_f32(periods);
        assert_eq!(timelines.number_at(after(4.1)), Some(20));
        assert_eq!(timelines.number_at(after(4.6)), Some(30));
        assert_eq!(timelines.number_at(after(6.0)), Some(40));
        assert_eq!(timelines.number_at(after(7.9)), Some(42));
    }

    #[test]
    fn a_frame_that_is_early_for_all_of_them_goes_without() {
        let (start, mut timelines) = (Instant::now(), Timelines::default());
        hear(&mut timelines, start, 0);
        assert_eq!(timelines.number_at(start), None, "it is seen sooner");
        let after = |periods: f32| start + PERIOD.mul_f32(periods);
        assert_eq!(timelines.number_at(after(2.0)), Some(0));
        assert_eq!(timelines.number_at(after(9.0)), None, "they are over");
    }
}

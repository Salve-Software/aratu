//! The position of a player as time goes on. Nothing is asked of the system while nobody reads it.

use std::cell::Cell;
use std::time::Duration;

use aratu_ui::{AppState, Timer, after, app_state, unowned, untrack};

use super::{Inner, Player};

const SECOND: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_millis(250);
const SHORTEST: Duration = Duration::from_millis(40);
// A bar across a phone has about as many pixels, and goes on by one of them each time.
const TICKS_OF_A_BAR: u32 = 600;
// Timers come late by some milliseconds, and "0:05" is to be there after five seconds.
const NEAR: Duration = Duration::from_millis(8);
const EARLY: Duration = Duration::from_millis(1);

#[derive(Default)]
pub(super) struct Ticks {
    is_read: Cell<bool>,
    next: Cell<Option<(Timer, Duration)>>,
}

impl Ticks {
    pub(super) fn stop(&self) {
        if let Some((timer, _)) = self.next.take() {
            timer.cancel();
        }
    }
}

fn step_for(duration: Option<Duration>, is_hidden: bool) -> Duration {
    if is_hidden {
        return SECOND;
    }
    let step = duration.map_or(LONGEST, |duration| duration / TICKS_OF_A_BAR);
    step.clamp(SHORTEST, LONGEST)
}

fn next_tick(position: Duration, step: Duration) -> Duration {
    let from = (position + NEAR).as_nanos();
    let next = |step: Duration| {
        let nanos = (from / step.as_nanos() + 1) * step.as_nanos();
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    };
    next(step).min(next(SECOND))
}

impl Player {
    pub(super) fn follow_position(self) {
        let Some(inner) = self.inner() else { return };
        if inner.ticks.is_read.replace(true) {
            return;
        }
        inner.playback.borrow_mut().look();
        let position = inner.playback.borrow().position();
        self.position.set_untracked(position);
        self.keep_time(&inner);
    }

    pub(super) fn keep_time(self, inner: &Inner) {
        inner.ticks.stop();
        let mut playback = inner.playback.borrow_mut();
        if !inner.ticks.is_read.get() || !playback.moves() {
            return;
        }
        playback.look();
        let is_hidden = untrack(app_state) == AppState::Hidden;
        let step = step_for(playback.duration(), is_hidden);
        let next = next_tick(playback.position(), step);
        let away = next.saturating_sub(playback.position());
        let away = away.div_f32(playback.settings().speed);
        let timer = unowned(|| after(away.saturating_sub(EARLY), move || self.tick()));
        inner.ticks.next.set(Some((timer, next)));
    }

    fn tick(self) {
        let Some(inner) = self.inner() else { return };
        let (readers, has_memos) = self.position.direct_readers();
        if readers.is_empty() && !has_memos {
            inner.ticks.is_read.set(false);
            return;
        }
        let due = inner.ticks.next.take().map(|(_, due)| due);
        self.change(|playback| {
            playback.look();
            if let Some(due) = due {
                playback.round_to(due, NEAR);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn millis(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn a_bar_moves_by_a_pixel_and_a_long_one_not_too_often() {
        assert_eq!(step_for(Some(Duration::from_secs(5)), false), SHORTEST);
        assert_eq!(step_for(Some(Duration::from_mins(1)), false), millis(100));
        assert_eq!(step_for(Some(Duration::from_hours(1)), false), LONGEST);
        assert_eq!(step_for(None, false), LONGEST);
        assert_eq!(step_for(Some(Duration::from_secs(5)), true), SECOND);
    }

    #[test]
    fn a_tick_comes_at_each_whole_second() {
        assert_eq!(next_tick(millis(0), millis(250)), millis(250));
        assert_eq!(next_tick(millis(251), millis(250)), millis(500));
        assert_eq!(next_tick(millis(990), millis(130)), millis(1_000));
        assert_eq!(
            next_tick(millis(999), millis(250)),
            millis(1_250),
            "it is there"
        );
        assert_eq!(next_tick(millis(1_300), SECOND), millis(2_000));
    }
}

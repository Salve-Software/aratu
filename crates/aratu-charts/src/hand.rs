//! The finger that reads a chart. It does so once it is held, goes sideways or taps, so that a page still
//! scrolls with a chart in it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use aratu_ui::{
    Element, Haptic, TapPosition, Timer, Touch, TouchHolder, TouchPhase, after, haptic, untrack,
    window_size,
};

use crate::reading::Reading;

const HELD_AFTER: Duration = Duration::from_millis(150);
const HELD_WHERE_IT_MAY_DRAG_AFTER: Duration = Duration::from_millis(250);
const MOVES_FROM: f32 = 6.0;
const EDGE_THAT_LEADS_BACK: f32 = 24.0;
const FELT_FROM: f32 = 8.0;

#[derive(Clone, Copy)]
enum State {
    Free,
    Waits { from: [f32; 2], hold: Timer },
    Reads,
}

struct Hand {
    reading: Reading,
    state: Cell<State>,
    is_no_tap: Cell<bool>,
}

impl Hand {
    fn put_down(self: &Rc<Self>, at: [f32; 2]) {
        self.is_no_tap.set(false);
        let hand = Rc::clone(self);
        let wait = if self.reading.goes_on() {
            HELD_WHERE_IT_MAY_DRAG_AFTER
        } else {
            HELD_AFTER
        };
        let hold = after(wait, move || hand.begin_to_read(at));
        self.state.set(State::Waits { from: at, hold });
    }

    fn begin_to_read(&self, at: [f32; 2]) {
        self.state.set(State::Reads);
        self.is_no_tap.set(true);
        self.read_at(at);
    }

    fn read_at(&self, at: [f32; 2]) {
        self.reading.finger.set(Some(at));
        let before = self.reading.x_of_mark();
        if self.reading.read_nearest_to(at[0]) {
            let both = before.zip(self.reading.x_of_mark());
            if both.is_some_and(|(before, now)| (now - before).abs() >= FELT_FROM) {
                haptic(Haptic::Selection);
            }
        }
    }

    fn let_go(&self) {
        if let State::Waits { hold, .. } = self.state.replace(State::Free) {
            hold.cancel();
        }
        self.reading.finger.set(None);
    }

    fn takes_what_moves(&self, touch: Touch) -> bool {
        if touch.holder == TouchHolder::Other {
            self.let_go();
            return false;
        }
        match self.state.get() {
            State::Free => return false,
            State::Reads => self.read_at(touch.at),
            State::Waits { from, hold } => {
                let [across, down] = [0, 1].map(|side| touch.at[side] - from[side]);
                if across.abs().max(down.abs()) < MOVES_FROM {
                    return false;
                }
                let start = touch.in_window[0] - across;
                let from_edge = start.min(untrack(window_size)[0] - start);
                let leads_back = from_edge < EDGE_THAT_LEADS_BACK;
                if across.abs() <= down.abs() || leads_back || self.reading.goes_on() {
                    self.let_go();
                    return false;
                }
                hold.cancel();
                self.begin_to_read(touch.at);
            }
        }
        true
    }

    fn tap(&self, x: f32) {
        if self.is_no_tap.replace(false) {
            return;
        }
        let was_read = self.reading.row.get_untracked().is_some();
        if !self.reading.read_nearest_to(x) && was_read {
            self.reading.read(None);
        }
    }
}

pub(crate) fn read_by_hand(chart: Element, reading: &Reading) -> Element {
    let hand = Rc::new(Hand {
        reading: reading.clone(),
        state: Cell::new(State::Free),
        is_no_tap: Cell::new(false),
    });
    let (tapping, left) = (Rc::clone(&hand), reading.clone());
    let heard = move |touch: Touch| match touch.phase {
        TouchPhase::Moved => hand.takes_what_moves(touch),
        TouchPhase::Began if matches!(hand.state.get(), State::Free) => {
            hand.put_down(touch.at);
            false
        }
        TouchPhase::Began | TouchPhase::Ended | TouchPhase::Cancelled => {
            hand.let_go();
            false
        }
    };
    chart
        .on_touch_within(heard)
        .on_tap_at(move |TapPosition { about, size }| tapping.tap(about[0] + size[0] / 2.0))
        .on_press_outside(move || left.read(None))
}

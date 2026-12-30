//! Waits a moment for what another thread knows, so that it is there in the frame which needs it.

use std::fmt;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::Headless;
use crate::headless::device::hold_back;
use crate::root::is_opening;
use crate::tape::{fact_of_now, is_played};

// About a frame.
const LONGEST_WAIT: Duration = Duration::from_millis(12);
// Until the first frame the user sees the launch screen of the system.
const LONGEST_WAIT_AT_LAUNCH: Duration = Duration::from_millis(100);
const LONGEST_WAIT_IN_TESTS: Duration = Duration::from_secs(1);
const LONGEST_WAIT_AS_IT_IS_PLAYED: Duration = Duration::from_secs(20);

enum State<T> {
    Awaited,
    Arrived(T),
    Late,
}

/// The first answer of a thread of its own, as that of a database, for which the UI thread waits a moment. So it is
/// there in the first frame, and no page says that there is nothing before that is known.
pub struct FirstAnswer<T> {
    state: Mutex<State<T>>,
    arrived: Condvar,
    held_back: Mutex<Option<Receiver<()>>>,
}

impl<T> fmt::Debug for FirstAnswer<T> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("FirstAnswer").finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn longest_wait() -> Duration {
    if Headless::is_running() {
        LONGEST_WAIT_IN_TESTS
    } else if is_opening() {
        LONGEST_WAIT_AT_LAUNCH
    } else {
        LONGEST_WAIT
    }
}

impl<T> FirstAnswer<T> {
    /// Makes one for the UI thread, which waits, and for the thread that answers, which gets a clone of the `Arc`.
    pub fn new() -> Arc<Self> {
        let held_back = hold_back();
        let state = if held_back.is_some() {
            State::Late
        } else {
            State::Awaited
        };
        Arc::new(Self {
            state: Mutex::new(state),
            arrived: Condvar::new(),
            held_back: Mutex::new(held_back),
        })
    }

    fn state(&self) -> MutexGuard<'_, State<T>> {
        lock(&self.state)
    }

    /// Gives the answer. It comes back if nobody waits for it any more, to be sent by the `Sender` of a `listen`.
    pub fn offer(&self, answer: T) -> Result<(), T> {
        let mut state = self.state();
        if !matches!(*state, State::Awaited) {
            drop(state);
            let held_back = lock(&self.held_back).take();
            if let Some(until_the_app_goes_on) = held_back {
                let _let_go = until_the_app_goes_on.recv();
            }
            return Err(answer);
        }
        *state = State::Arrived(answer);
        self.arrived.notify_one();
        Ok(())
    }

    /// Returns the answer if it comes within a frame, or within 100 ms while the app opens. `later` sends it as if
    /// `offer` had given it back: a session that is played again needs that for an answer which was late.
    pub fn wait(&self, later: impl FnOnce(T)) -> Option<T> {
        let mut awaited = is_played().then(|| self.take_within(LONGEST_WAIT_AS_IT_IS_PLAYED));
        let was_in_time = fact_of_now("first rows", || {
            awaited
                .get_or_insert_with(|| self.take_within(longest_wait()))
                .is_some()
        });
        let answer = awaited.flatten();
        if was_in_time {
            return answer;
        }
        answer.map(later);
        None
    }

    fn take_within(&self, longest: Duration) -> Option<T> {
        let is_awaited = |state: &mut State<T>| matches!(state, State::Awaited);
        let waited = (self.arrived).wait_timeout_while(self.state(), longest, is_awaited);
        let (mut state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        match std::mem::replace(&mut *state, State::Late) {
            State::Arrived(answer) => Some(answer),
            State::Awaited | State::Late => None,
        }
    }
}

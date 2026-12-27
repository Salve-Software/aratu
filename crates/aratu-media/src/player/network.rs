//! A player that lost its server or its network, and tries again.

use std::cell::Cell;
use std::time::Duration;

use aratu_ui::{Timer, after, effect, is_online, unowned, untrack};

use super::{Inner, Player};
use crate::playback::Playback;

// Two minutes in all, while the state is `Waiting`.
const PAUSES: [u64; 7] = [1, 2, 4, 8, 15, 30, 60];

#[derive(Default)]
pub(super) struct Tries {
    count: Cell<usize>,
    next: Cell<Option<Timer>>,
}

impl Tries {
    pub(super) fn stop(&self) {
        if let Some(timer) = self.next.take() {
            timer.cancel();
        }
    }
}

impl Player {
    // The system tells of the network only once something waits for it.
    pub(super) fn follow_network(self) {
        let was_offline = Cell::new(false);
        effect(move || {
            if !self.awaits_network.get() {
                return;
            }
            let is_online = is_online();
            if was_offline.replace(!is_online) && is_online {
                untrack(|| self.try_again());
            }
        });
    }

    pub(super) fn keep_trying(self, inner: &Inner) {
        let playback = inner.playback.borrow();
        if !playback.awaits_network() {
            inner.tries.count.set(0);
        }
        if !playback.is_lost() {
            return inner.tries.stop();
        }
        let next = inner.tries.next.take().unwrap_or_else(|| {
            let pause = PAUSES.get(inner.tries.count.get()).copied();
            let pause = Duration::from_secs(pause.unwrap_or_default());
            unowned(|| after(pause, move || self.try_again()))
        });
        inner.tries.next.set(Some(next));
    }

    fn try_again(self) {
        let Some(inner) = self.inner() else { return };
        inner.tries.stop();
        let count = inner.tries.count.get();
        inner.tries.count.set(count + 1);
        if count == PAUSES.len() {
            return self.change(Playback::give_up);
        }
        self.change(Playback::begin_loading_again);
        self.open();
    }
}

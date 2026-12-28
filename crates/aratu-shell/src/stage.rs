//! What a shell gives an app in a call, for who plays the calls of another time.

use std::time::Instant;

use aratu_scene::Scene;

use crate::{Cx, Requests, View, Waker};

/// The times that belong to a call: when its input was, and when what it draws is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Times {
    pub input: Option<Instant>,
    pub seen: Option<Instant>,
}

/// What an app asks of its shell in calls that nobody but a player makes.
pub struct Stage {
    requests: Requests,
    waker: Waker,
}

impl Default for Stage {
    fn default() -> Self {
        Self::new(Waker::new(|| {}))
    }
}

impl Stage {
    pub fn new(waker: Waker) -> Self {
        Self {
            requests: Requests::default(),
            waker,
        }
    }

    pub fn call<R>(
        &mut self,
        scene: &mut Scene,
        view: View,
        times: Times,
        call: impl FnOnce(&mut Cx) -> R,
    ) -> R {
        self.requests.frame = false;
        self.requests.views.clear();
        call(&mut Cx {
            scene,
            view,
            requests: &mut self.requests,
            waker: &self.waker,
            input_time: times.input,
            seen_at: times.seen,
        })
    }

    /// Returns whether the app asked for a frame in the last call.
    pub fn wants_frame(&self) -> bool {
        self.requests.frame
    }

    /// Returns when the app asked for a call since this was last taken.
    pub fn take_frame_at(&mut self) -> Option<Instant> {
        self.requests.frame_at.take()
    }
}

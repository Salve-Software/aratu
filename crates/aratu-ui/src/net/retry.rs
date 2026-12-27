//! Requests that wait for a network instead of failing without one.

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use aratu_net::{Error, Method};

use super::network;

// The system tells that a network is gone some time after the requests that failed by it.
const PAUSE: Duration = Duration::from_secs(1);
const TRY_WITHOUT_ITS_WORD_AFTER: Duration = Duration::from_mins(1);
const TRIES_WITH_A_NETWORK: u32 = 3;

thread_local! {
    static PAUSES: Cell<usize> = const { Cell::new(0) };
}

struct Pause;

impl Pause {
    fn begin() -> Self {
        PAUSES.set(PAUSES.get() + 1);
        Self
    }
}

impl Drop for Pause {
    fn drop(&mut self) {
        PAUSES.set(PAUSES.get() - 1);
    }
}

pub(super) fn is_any_pausing() -> bool {
    PAUSES.get() > 0
}

pub(super) trait Retry {
    fn goes_again<'a>(&'a mut self, error: &'a Error) -> Pin<Box<dyn Future<Output = bool> + 'a>>;
}

pub(super) struct WaitForNetwork {
    method: Method,
    failures: u32,
}

impl WaitForNetwork {
    pub(super) fn new(method: Method) -> Self {
        network::follow();
        Self {
            method,
            failures: 0,
        }
    }

    // A server may have done what a lost request asked for, and a second one would do it twice.
    fn may_repeat(&self, error: &Error) -> bool {
        let only_once = matches!(self.method, Method::Post | Method::Patch);
        match error {
            Error::Unreachable => true,
            Error::TimedOut | Error::Other(_) => !only_once,
            _ => false,
        }
    }

    async fn wait(&mut self, error: &Error) -> bool {
        if !self.may_repeat(error) {
            return false;
        }
        let pause = Pause::begin();
        let is_offline = network::becomes(false, PAUSE).await;
        drop(pause);
        if is_offline {
            self.failures = 0;
            network::becomes(true, TRY_WITHOUT_ITS_WORD_AFTER).await;
            return true;
        }
        self.failures += 1;
        *error == Error::Unreachable && self.failures < TRIES_WITH_A_NETWORK
    }
}

impl Retry for WaitForNetwork {
    fn goes_again<'a>(&'a mut self, error: &'a Error) -> Pin<Box<dyn Future<Output = bool> + 'a>> {
        Box::pin(self.wait(error))
    }
}

//! What the two numbers of an error of `MediaPlayer` mean for an app.

use crate::event::{Error, Event};

const SERVER_DIED: i64 = 100;
const TIMED_OUT: i64 = -110;
const MALFORMED: i64 = -1_007;
const UNSUPPORTED: i64 = -1_010;

pub(super) fn event_of(what: i64, extra: i64) -> Event {
    let error = match (what, extra) {
        (SERVER_DIED, _) => return Event::ServerDied,
        (_, TIMED_OUT | -1_005..=-1_001) => Error::Unreachable,
        (_, MALFORMED | UNSUPPORTED) => Error::Unsupported,
        _ => Error::Failed(format!("MediaPlayer failed with {what} and {extra}")),
    };
    Event::Failed(error)
}

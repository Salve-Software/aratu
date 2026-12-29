//! What a system tells of what it plays.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::controls::MediaButton;
use crate::session::News;

/// Why something does not play.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum Error {
    /// No server answered, or there is no network. It loads again once there is one.
    #[error("no server answered, or there is no network")]
    Unreachable,
    #[error("there is nothing to play at this place")]
    NotFound,
    #[error("the system cannot play this kind of file")]
    Unsupported,
    #[error("it could not be played: {0}")]
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    Ready(Loaded),
    FilmSize([f32; 2]),
    FilmShown,
    Started,
    Waiting,
    Stopped,
    Sought,
    Ended,
    Failed(Error),
    ServerDied,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Loaded {
    pub duration: Option<Duration>,
    pub film_size: Option<[f32; 2]>,
}

// An event of what was loaded before has an older number, and nobody wants to hear it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub load: u32,
    pub event: Event,
}

pub type Tell = Arc<dyn Fn(Told) + Send + Sync>;

// Any thread tells it a player, which hears it in a turn of its own app.
#[derive(Serialize, Deserialize)]
pub(crate) enum Word {
    Told(Told),
    News(News),
    Pressed(MediaButton),
}

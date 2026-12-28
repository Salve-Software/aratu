//! What a page tells its app.

use serde::{Deserialize, Serialize};

/// Why a page did not load, as the system says it. Each system has numbers of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{url} did not load: {message}")]
pub struct LoadError {
    pub url: String,
    pub message: String,
    pub code: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct PageState {
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) progress: f32,
    pub(crate) is_loading: bool,
    pub(crate) can_go_back: bool,
    pub(crate) can_go_forward: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum PageEvent {
    Changed(PageState),
    Failed(LoadError),
    Scrolled([f32; 2]),
    ProcessEnded,
}

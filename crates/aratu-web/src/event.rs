//! What a page tells its app, and what a session has of it.

use aratu_ui::{Written, address_without_values};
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum PageEvent {
    Changed(PageState),
    Arrived { http_error: Option<u16> },
    Finished,
    Failed(LoadError),
    Scrolled([f32; 2]),
    ProcessEnded,
}

impl PageEvent {
    pub(crate) const WRITTEN: Written<Self> = Written {
        write: |event| serde_json::to_vec(&event.without_secrets()).unwrap_or_default(),
        read: |json| serde_json::from_slice(json).ok(),
    };

    fn without_secrets(&self) -> Self {
        let mut event = self.clone();
        match &mut event {
            Self::Changed(PageState { url, .. }) | Self::Failed(LoadError { url, .. }) => {
                *url = address_without_values(url);
            }
            Self::Arrived { .. } | Self::Finished | Self::Scrolled(_) | Self::ProcessEnded => {}
        }
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_a_tape(event: &PageEvent) -> PageEvent {
        let written = (PageEvent::WRITTEN.write)(event);
        (PageEvent::WRITTEN.read)(&written).expect("what was written")
    }

    #[test]
    fn a_session_knows_where_a_page_went_and_not_what_lets_somebody_in() {
        let secret = "4-0Ab";
        let address = format!("my-app://signed-in?code={secret}&state=x");
        let events = [
            PageEvent::Changed(PageState {
                url: address.clone(),
                ..PageState::default()
            }),
            PageEvent::Failed(LoadError {
                url: address,
                message: "no connection".into(),
                code: -6,
            }),
        ];
        for event in events {
            let told = format!("{:?}", on_a_tape(&event));
            assert!(!told.contains(secret), "{told}");
            let is_where = told.contains("my-app://signed-in?code=private&state=private");
            assert!(is_where, "{told}");
        }
    }

    #[test]
    fn what_is_no_secret_is_played_as_it_was() {
        for event in [
            PageEvent::Arrived {
                http_error: Some(404),
            },
            PageEvent::Finished,
            PageEvent::Scrolled([0.0, 12.5]),
            PageEvent::ProcessEnded,
        ] {
            assert_eq!(on_a_tape(&event), event);
        }
    }
}

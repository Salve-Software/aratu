//! What a page tells its app, and what a session has of it.

use aratu_ui::{Written, address_without_values, text_without_secrets};
use serde::{Deserialize, Serialize};

const ROUNDING: f32 = 1.0;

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Scrolled {
    pub(crate) offset: [f32; 2],
    pub(crate) content: [f32; 2],
    pub(crate) shown: [f32; 2],
}

// How far down a page has been in sight since it arrived. A page that is laid out anew, as when the phone is
// turned, has to be read again. One that was read stays so if two fingers zoom it, which leaves its proportions,
// or if it has other room by then, as when a button came.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Seen {
    down_to: f32,
    content: [f32; 2],
    room: [f32; 2],
}

impl Seen {
    pub(crate) fn with(self, now: Scrolled) -> Self {
        let [width, height] = now.content;
        let zoomed = self.content[1] * width / self.content[0];
        let is_zoomed = (zoomed - height).abs() <= ROUNDING + height / 1_000.0;
        let has_other_room = self.is_all() && self.room != now.shown;
        let is_laid_out_anew = self.content[0] != width || self.content[1] > height;
        let before = if is_zoomed {
            self.down_to / self.content[1] * height
        } else if is_laid_out_anew && !has_other_room {
            0.0
        } else {
            self.down_to
        };
        let last_line = now.offset[1] + now.shown[1];
        let down_to = before.max(last_line).min(height);
        let is_read_still = has_other_room && down_to >= height - ROUNDING;
        Self {
            down_to,
            content: now.content,
            room: if is_read_still { self.room } else { now.shown },
        }
    }

    pub(crate) fn is_all(self) -> bool {
        let height = self.content[1];
        height > 0.0 && self.down_to >= height - ROUNDING
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum PageEvent {
    Changed(PageState),
    Arrived { http_error: Option<u16> },
    Finished,
    Failed(LoadError),
    Scrolled(Scrolled),
    Caught { rule: usize, address: String },
    Said { listener: usize, text: String },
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
            Self::Changed(PageState { url: address, .. })
            | Self::Failed(LoadError { url: address, .. })
            | Self::Caught { address, .. } => *address = address_without_values(address),
            Self::Said { text, .. } => *text = text_without_secrets(text),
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
                url: address.clone(),
                message: "no connection".into(),
                code: -6,
            }),
            PageEvent::Caught { rule: 1, address },
            PageEvent::Said {
                listener: 0,
                text: format!(r#"{{"token":"{secret}"}}"#),
            },
        ];
        for event in events {
            let told = format!("{:?}", on_a_tape(&event));
            assert!(!told.contains(secret), "{told}");
            let is_where = told.contains("my-app://signed-in?code=private&state=private");
            assert!(
                is_where || told.contains(r#"{\"token\":\"xxxxx\"}"#),
                "{told}"
            );
        }
    }

    #[test]
    fn what_is_no_secret_is_played_as_it_was() {
        for event in [
            PageEvent::Arrived {
                http_error: Some(404),
            },
            PageEvent::Finished,
            PageEvent::Scrolled(Scrolled {
                offset: [0.0, 12.5],
                content: [320.0, 900.0],
                shown: [320.0, 480.0],
            }),
            PageEvent::Said {
                listener: 2,
                text: "low tide at six".into(),
            },
            PageEvent::ProcessEnded,
        ] {
            assert_eq!(on_a_tape(&event), event);
        }
    }

    const TERMS: Scrolled = Scrolled {
        offset: [0.0; 2],
        content: [320.0, 900.0],
        shown: [320.0, 480.0],
    };

    fn scrolled(down: f32) -> Scrolled {
        Scrolled {
            offset: [0.0, down],
            ..TERMS
        }
    }

    #[test]
    fn a_page_is_seen_to_its_end_once_its_last_line_was_in_sight() {
        let nothing = Seen::default();
        assert!(!nothing.is_all(), "nobody knows how long it is");
        assert!(!nothing.with(TERMS).is_all());
        assert!(!nothing.with(scrolled(400.0)).is_all());
        assert!(nothing.with(scrolled(419.6)).is_all(), "a phone rounds");
        let short = Scrolled {
            content: [320.0, 200.0],
            ..TERMS
        };
        assert!(nothing.with(short).is_all(), "all of it is in sight");
    }

    #[test]
    fn what_was_seen_stays_so_unless_the_page_changes() {
        let seen = Seen::default().with(scrolled(460.0));
        assert!(seen.with(TERMS).is_all(), "it is scrolled back");
        let shorter = Scrolled {
            shown: [320.0, 420.0],
            ..scrolled(420.0)
        };
        assert!(
            seen.with(shorter).is_all(),
            "a button took some of its room"
        );
        for content in [[320.0, 1_800.0], [568.0, 600.0], [320.0, 700.0]] {
            let changed = Scrolled { content, ..TERMS };
            assert!(!seen.with(changed).is_all(), "{content:?}");
        }
    }

    #[test]
    fn a_page_is_read_no_further_by_two_fingers() {
        let zoomed = |down: f32| Scrolled {
            offset: [0.0, down],
            content: [512.0, 1_440.3],
            ..TERMS
        };
        let half = Seen::default().with(TERMS).with(zoomed(0.0));
        assert!(!half.is_all());
        assert!(!half.with(zoomed(900.0)).is_all());
        assert!(half.with(zoomed(960.0)).is_all());
        let read = Seen::default().with(scrolled(420.0));
        assert!(read.with(zoomed(0.0)).is_all());
        assert!(read.with(zoomed(0.0)).with(TERMS).is_all());
    }

    #[test]
    fn a_button_that_comes_at_the_end_does_not_go_again() {
        let whole = Scrolled {
            content: [320.0, 480.0],
            ..TERMS
        };
        let seen = Seen::default().with(whole);
        let with_button = |content| Scrolled {
            content,
            shown: [320.0, 420.0],
            ..TERMS
        };
        let first = seen.with(with_button([320.0, 480.0]));
        for content in [[320.0, 470.0], [305.0, 470.0]] {
            assert!(first.with(with_button(content)).is_all(), "{content:?}");
            assert!(seen.with(with_button(content)).is_all(), "at once");
        }
        assert!(!first.with(with_button([320.0, 900.0])).is_all());
    }
}

//! What the app does by itself, for benchmarks.

use std::str::FromStr;
use std::time::Duration;

use aratu_ui::{Signal, after, fling};

use crate::{MESSAGES, Nav, Screen};

/// How long `Pages` stays before it opens a message or goes back.
const PACE: Duration = Duration::from_millis(700);
/// How long `Fling` waits before it throws the inbox the other way.
const REST: Duration = Duration::from_secs(4);

/// Opens messages and goes back, or throws the inbox at a speed down and back up, over and over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Script {
    Pages,
    Fling(f32),
}

impl Script {
    pub fn start(self, nav: Nav, scrolled: Signal<f64>) {
        match self {
            Self::Pages => page(nav, 0),
            Self::Fling(speed) => after(Duration::from_millis(500), move || throw(scrolled, speed)),
        };
    }
}

/// `pages`, or `fling` and a speed in points a second.
impl FromStr for Script {
    type Err = String;

    fn from_str(script: &str) -> Result<Self, String> {
        let speed = script.strip_prefix("fling ").map(str::parse);
        match (script, speed) {
            ("pages", _) => Ok(Self::Pages),
            (_, Some(Ok(speed))) => Ok(Self::Fling(speed)),
            _ => Err(format!("expected `pages` or `fling 3000`, got {script:?}")),
        }
    }
}

fn page(nav: Nav, turn: usize) -> aratu_ui::Timer {
    after(PACE, move || {
        if !nav.pop() {
            nav.push(Screen::Message(turn % MESSAGES));
        }
        page(nav, turn + 1);
    })
}

fn throw(scrolled: Signal<f64>, speed: f32) {
    fling(scrolled, speed);
    after(REST, move || throw(scrolled, -speed));
}

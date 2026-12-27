//! What says that it loads, and never stops.

use aratu_ui::Phrase;

use crate::exploration::{Exploration, Reached};
use crate::finding::{Finding, Rule};
use crate::phone::Phone;
use crate::report::{Found, Proof};
use crate::screen::{Screen, quoted};
use crate::session::Way;
use crate::step::Step;

const SECONDS_TO_LOAD: u32 = 10;

// By the word that `spinner` and all that has one gives to a screen reader.
pub(crate) fn still_loads(screen: &Screen) -> Option<Finding> {
    let word = Phrase::Loading.text();
    let mut elements = screen.seen();
    let (at, name, seen) = elements.find_map(|(at, _, seen)| {
        let label = &screen.access(at)?.label;
        let is_loading = *label == word || label.ends_with(&format!(", {word}"));
        is_loading.then(|| (at, quoted(label), seen))
    })?;
    Some(screen.finding(
        Rule::LoadsForever,
        (at, seen),
        format!("this says {name}, and still does when all servers have answered and time went by"),
        "end it in each case, also when the server fails: a `return` or a `?` before that leaves it on",
    ))
}

impl Exploration {
    pub(crate) fn wait_for_loading(&mut self, way: &Way) -> Reached<()> {
        let Some(mut session) = self.follow(way)? else {
            return Ok(());
        };
        self.take(&mut session, &Step::Wait(SECONDS_TO_LOAD))?;
        let screen = self.read(&mut session)?;
        if let Some(finding) = still_loads(&screen) {
            let way = session.way.clone();
            self.note(Found::new(finding, Phone::Usual, way, Proof::Loads));
        }
        Ok(())
    }
}

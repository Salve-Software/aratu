//! What is wrong with the screen that a test has open.

use aratu_ui::Headless;

use crate::finding::Finding;
use crate::rules;
use crate::screen::Screen;

/// Ends the test with what is wrong with the screen that is shown.
#[track_caller]
pub fn check(app: &mut Headless) {
    let findings = look(app);
    if !findings.is_empty() {
        let told: Vec<String> = findings.iter().map(Finding::to_string).collect();
        panic!("on this screen\n\n{}", told.join("\n"));
    }
}

/// Returns what is wrong with the screen that is shown.
pub fn look(app: &mut Headless) -> Vec<Finding> {
    let picture = app.picture();
    let findings = rules::judge(&Screen::of(app), Some(&picture));
    let mut kept: Vec<Finding> = Vec::new();
    for finding in findings {
        let is_told = |known: &Finding| known.rule == finding.rule && known.place == finding.place;
        if finding.place.is_none() || !kept.iter().any(is_told) {
            kept.push(finding);
        }
    }
    kept
}

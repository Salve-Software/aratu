//! Controls that are too small for a finger.

use std::collections::BTreeMap;

use aratu_ui::Role;

use crate::finding::{Finding, Rule};
use crate::screen::{Screen, quoted};

const FINGER: f32 = 44.0;
const LEAST: f32 = 28.0;
const LEAST_FOR_TEXT: f32 = 24.0;
const MANY_BESIDE: usize = 6;

// As the days of a month, of which the first week may have a few.
fn is_in_grid(screen: &Screen, at: usize) -> bool {
    let alike = screen
        .controls()
        .filter(|(other, ..)| screen.source(*other) == screen.source(at));
    let mut in_row: BTreeMap<i32, usize> = BTreeMap::new();
    for (other, ..) in alike {
        let top = screen.elements[other].frame.y.round() as i32;
        *in_row.entry(top).or_default() += 1;
    }
    in_row.values().any(|count| *count >= MANY_BESIDE)
}

pub(crate) fn judge(screen: &Screen, findings: &mut Vec<Finding>) {
    for (at, access, _) in screen.controls() {
        if access.role != Role::Button || !screen.hears_tap(at) {
            continue;
        }
        let element = &screen.elements[at];
        let (wide, tall) = (element.frame.w, element.frame.h);
        let is_small = if element.text.is_empty() {
            wide.min(tall) < LEAST || wide.max(tall) < FINGER && !is_in_grid(screen, at)
        } else {
            tall < LEAST_FOR_TEXT
        };
        if !is_small {
            continue;
        }
        let name = quoted(&access.label);
        findings.push(screen.finding(
            Rule::SmallControl,
            (at, element.frame),
            format!("{name} is {wide:.0} by {tall:.0} points, too small for a finger"),
            "make it 44 by 44 at least, with a `padding`, or `.min_width(44.0).min_height(44.0)`",
        ));
    }
}

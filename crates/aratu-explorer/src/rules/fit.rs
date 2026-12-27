//! Controls that run out of the box that they are in, as the buttons of a row that has no room for all.

use crate::finding::{Finding, Rule};
use crate::screen::{LEFT, RIGHT, SIDES, Screen, past, quoted};

const SLACK: f32 = 2.0;

pub(crate) fn judge(screen: &Screen, findings: &mut Vec<Finding>) {
    for (at, access, _) in screen.controls() {
        findings.extend(out_of_its_box(screen, at, &access.label));
    }
}

// Of what is laid out in it, as for texts. What lies over an edge on purpose is `absolute`.
fn out_of_its_box(screen: &Screen, at: usize, label: &str) -> Option<Finding> {
    let mut in_flow = screen.outward(at).take_while(|around| {
        let element = &screen.elements[*around];
        !element.is_absolute && !screen.scrolls_or_zooms(*around)
    });
    let control = screen.elements[in_flow.next()?].frame;
    let around = in_flow.find(|around| screen.elements[*around].looks.is_box)?;
    let past = past(screen.elements[around].frame, control);
    let side = [LEFT, RIGHT].into_iter().find(|side| past[*side] > SLACK)?;
    let by = past[side];
    Some(screen.finding(
        Rule::Overflow,
        (at, control),
        format!(
            "{} goes {by:.0} points past the {} of the box that it is in",
            quoted(label),
            SIDES[side]
        ),
        "a `row` whose content may be too wide takes `.wrap()`, or each part of it `.flex(1.0)`",
    ))
}

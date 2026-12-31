//! A screen on which there is nothing, and no words that say why.

use aratu_ui::{Rect, Role};

use crate::finding::{Finding, Rule};
use crate::screen::{Screen, holds};

const LEAST_HEIGHT: f32 = 0.5;
const LEAST_WIDTH: f32 = 0.8;

pub(crate) fn judge(screen: &Screen, findings: &mut Vec<Finding>) {
    let has_field = screen
        .controls()
        .any(|(_, access, _)| access.field.is_some());
    let has_words = screen.seen().any(|(at, element, _)| {
        let access = screen.access(at);
        let is_title = access.is_some_and(|it| it.role == Role::Header);
        let is_shown = !element.looks.lines.is_empty() && !element.text.is_empty();
        let is_read = element.scroll.is_none() && access.is_some_and(|it| !it.label.is_empty());
        (is_shown || is_read) && !is_title && screen.control_around(at).is_none()
    });
    if has_field || has_words || screen.has_overlay() {
        return;
    }
    let empty = screen.seen().find(|(_, element, seen)| {
        let is_large =
            seen.h >= screen.window.h * LEAST_HEIGHT && seen.w >= screen.window.w * LEAST_WIDTH;
        element.scroll.is_some() && is_large && !has_anything_in(screen, *seen)
    });
    findings.extend(empty.map(|(at, _, seen)| {
        screen.finding(
            Rule::NothingToSee,
            (at, seen),
            "there is nothing on this screen: what is in this is empty, and no words say so".into(),
            "show an `empty_state` in its place while it is empty, or a `loading_state` while it waits",
        )
    }));
}

fn has_anything_in(screen: &Screen, area: Rect) -> bool {
    screen.seen().any(|(_, element, seen)| {
        let looks = &element.looks;
        let is_behind = holds(element.frame, area, 1.0);
        let is_painted = matches!(element.kind, "image" | "canvas" | "field")
            || (looks.is_box || looks.may_hide) && !is_behind;
        let mut inks = looks.lines.iter().map(|line| line.ink);
        is_painted && seen.intersection(area).is_some()
            || inks.any(|ink| ink.intersection(area).is_some())
    })
}

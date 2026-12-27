//! Texts and controls that are over each other.

use aratu_ui::{Access, Inspected, Rect};

use crate::finding::{Finding, Rule};
use crate::screen::{BOTTOM, LEFT, Screen, center_of, holds, quoted};

const LEAST_SHARED: f32 = 0.3;
const LEAST_SIDE: f32 = 6.0;

pub(crate) fn judge(screen: &Screen, findings: &mut Vec<Finding>) {
    judge_texts(screen, findings);
    judge_controls(screen, findings);
}

fn area(rect: Rect) -> f32 {
    rect.w * rect.h
}

fn shared_ink(
    screen: &Screen,
    one: (usize, &Inspected),
    other: (usize, &Inspected),
) -> Option<Rect> {
    let is_seen = |at: usize, shared: Rect| {
        let center @ [x, y] = center_of(shared);
        let clip = screen.elements[at].clip;
        clip.is_none_or(|clip| clip.contains(x, y)) && !screen.is_covered(at, center)
    };
    let pairs = one.1.looks.lines.iter().flat_map(|line| {
        let others = other.1.looks.lines.iter();
        others.map(move |over| (line.ink, over.ink))
    });
    pairs.into_iter().find_map(|(line, over)| {
        let shared = line.intersection(over)?.intersection(screen.window)?;
        let is_much = area(shared) > area(line).min(area(over)) * LEAST_SHARED;
        let are_seen = is_seen(one.0, shared) && is_seen(other.0, shared);
        (is_much && are_seen).then_some(shared)
    })
}

// One of the two stays as a finger scrolls or zooms the other one, which then goes out from under it.
fn can_part(screen: &Screen, one: usize, other: usize) -> bool {
    let is_moved = |at: usize| (LEFT..=BOTTOM).any(|side| screen.travel(at, side) >= 1.0);
    screen.mover(one) != screen.mover(other) && (is_moved(one) || is_moved(other))
}

fn judge_texts(screen: &Screen, findings: &mut Vec<Finding>) {
    let texts: Vec<(usize, &Inspected)> = screen.texts().map(|(at, text, _)| (at, text)).collect();
    for (number, one) in texts.iter().enumerate() {
        for other in &texts[number + 1..] {
            if one.1.text == other.1.text && !one.1.text.is_empty() {
                continue;
            }
            let Some(shared) = shared_ink(screen, *one, *other) else {
                continue;
            };
            if can_part(screen, one.0, other.0) {
                continue;
            }
            let [under, over] = [one, other].map(|(at, _)| screen.name(*at));
            findings.push(screen.finding(
                Rule::Overlap,
                (other.0, shared),
                format!("{over} is written over {under}"),
                "keep them apart with a `gap`, and let what is around them grow with its content",
            ));
        }
    }
}

fn judge_controls(screen: &Screen, findings: &mut Vec<Finding>) {
    let is_open = |(_, access, _): &(usize, &Access, Rect)| !access.state.disabled;
    let controls: Vec<(usize, &Access, Rect)> = screen.controls().filter(is_open).collect();
    for (number, (one, under, first)) in controls.iter().enumerate() {
        for (other, over, second) in &controls[number + 1..] {
            let are_nested = holds(*first, *second, 1.0) || holds(*second, *first, 1.0);
            let shared = first.intersection(*second).filter(|_| !are_nested);
            let shared = shared.filter(|it| it.w >= LEAST_SIDE && it.h >= LEAST_SIDE);
            let is_within = screen.is_within(*other, *one) || screen.is_within(*one, *other);
            let Some(shared) = shared.filter(|_| !is_within && !can_part(screen, *one, *other))
            else {
                continue;
            };
            let [under, over] = [under, over].map(|access| quoted(&access.label));
            findings.push(screen.finding(
                Rule::Overlap,
                (*other, shared),
                format!("{over} is over {under}, so that a finger there finds only one of them"),
                "put them beside each other, or one below the other",
            ));
        }
    }
}

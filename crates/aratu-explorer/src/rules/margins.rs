//! Content with no room between it and the edge of the window, or of the box that it is in.

use aratu_ui::{Image, Inspected, Rect};

use super::contrast::{pixel, ratio};
use crate::finding::{Finding, Rule};
use crate::screen::{BOTTOM, LEFT, RIGHT, SIDES, Screen, TOP, center_of, past};

const LEAST: f32 = 4.0;
const LEAST_IN_BOX: f32 = 2.0;
const LEAST_CONTRAST_OF_EDGE: f32 = 1.02;
const BESIDE_EDGE: f32 = 4.0;
const LEAST_RADIUS: f32 = 4.0;
const LEAST_HEIGHT_OF_CARD: f32 = 24.0;
const PADDING: &str = "give what is around it a `padding`, of 16 points for most";

pub(crate) fn judge(screen: &Screen, picture: Option<&Image>, findings: &mut Vec<Finding>) {
    let picture = picture.filter(|_| !screen.is_enlarged);
    for (at, text, _) in screen.texts() {
        let found = text_at_window(screen, at, text);
        let in_box = || text_at_box(screen, picture?, at, text);
        findings.extend(found.or_else(in_box));
    }
    let Some(picture) = picture else {
        return;
    };
    for (at, element, _) in screen.seen() {
        findings.extend(card_at_window(screen, picture, at, element));
    }
}

fn goes_across(screen: &Screen, at: usize) -> bool {
    screen.travel(at, LEFT) + screen.travel(at, RIGHT) > 0.0
}

fn ink_of(text: &Inspected) -> Option<Rect> {
    let inks = text.looks.lines.iter().map(|line| line.ink);
    inks.reduce(Rect::union)
}

fn nearest_side(outer: Rect, inner: Rect) -> (usize, f32) {
    let past = past(outer, inner);
    let side = if past[LEFT] > past[RIGHT] {
        LEFT
    } else {
        RIGHT
    };
    (side, past[side])
}

fn text_at_window(screen: &Screen, at: usize, text: &Inspected) -> Option<Finding> {
    let ink = ink_of(text)?;
    let (side, past) = nearest_side(screen.window, ink);
    let is_at_edge = past > -LEAST && past <= 1.0;
    (is_at_edge && !goes_across(screen, at)).then(|| {
        let name = screen.name(at);
        screen.finding(
            Rule::NoMargin,
            (at, ink),
            format!("{name} touches the {} edge of the window", SIDES[side]),
            PADDING,
        )
    })
}

// A text with a color behind it is its own box.
fn text_at_box(screen: &Screen, picture: &Image, at: usize, text: &Inspected) -> Option<Finding> {
    let around = screen
        .outward(at)
        .skip(1)
        .find(|around| screen.elements[*around].looks.is_box)?;
    let edge = screen.elements[around].frame;
    let ink = ink_of(text)?;
    let (side, past) = nearest_side(edge, ink);
    let is_own = text.text.is_empty() || text.looks.is_box || goes_across(screen, at);
    let is_part = edge.w < screen.window.w - 1.0;
    let is_at_edge = past > -LEAST_IN_BOX && past <= 1.0;
    if is_own || !is_part || !is_at_edge || !has_visible_edge(screen, picture, edge, side) {
        return None;
    }
    let name = screen.name(at);
    Some(screen.finding(
        Rule::NoMargin,
        (at, ink),
        format!("{name} touches the edge of the box that it is in"),
        "give the box a `padding`, of 12 or 16 points for most",
    ))
}

// What touches the top or the bottom as well is a part of the window, such as a sheet.
fn card_at_window(
    screen: &Screen,
    picture: &Image,
    at: usize,
    element: &Inspected,
) -> Option<Finding> {
    let frame = element.frame;
    let past = past(screen.window, frame);
    let is_flush = |side: usize| past[side].abs() <= 1.0;
    let [top_left, top_right, bottom_left, bottom_right] = element.looks.radii;
    let is_round = |side: usize| match side {
        LEFT => top_left.min(bottom_left) >= LEAST_RADIUS,
        _ => top_right.min(bottom_right) >= LEAST_RADIUS,
    };
    let side = [LEFT, RIGHT]
        .into_iter()
        .find(|side| is_flush(*side) && is_round(*side))?;
    let is_card = element.looks.is_box
        && frame.h >= LEAST_HEIGHT_OF_CARD
        && past[TOP] < -1.0
        && past[BOTTOM] < -1.0;
    let is_seen = |side| has_visible_edge(screen, picture, frame, side);
    let is_told = is_card && !goes_across(screen, at) && [TOP, BOTTOM].into_iter().any(is_seen);
    is_told.then(|| {
        screen.finding(
            Rule::NoMargin,
            (at, frame),
            format!(
                "a box with round corners touches the {} edge of the window",
                SIDES[side]
            ),
            PADDING,
        )
    })
}

fn has_visible_edge(screen: &Screen, picture: &Image, edge: Rect, side: usize) -> bool {
    let [x, y] = center_of(edge);
    let beside = |by: f32| match side {
        LEFT => [edge.x - by, y],
        TOP => [x, edge.y - by],
        RIGHT => [edge.x + edge.w + by, y],
        _ => [x, edge.y + edge.h + by],
    };
    let [inside, outside] =
        [-BESIDE_EDGE, BESIDE_EDGE].map(|by| pixel(screen, picture, beside(by)));
    let colors = inside.zip(outside);
    colors.is_some_and(|(inside, outside)| ratio(inside, outside) >= LEAST_CONTRAST_OF_EDGE)
}

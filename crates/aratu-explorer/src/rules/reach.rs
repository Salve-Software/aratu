//! What a finger cannot get to: past the end of the window, under the keyboard, or behind something.

use aratu_ui::{Access, Inspected, Rect};

use crate::finding::{Finding, Rule};
use crate::screen::{BOTTOM, RIGHT, SIDES, Screen, TOP, center_of, holds, part_in, quoted};

const LEAST_SEEN: f32 = 0.6;
const LARGEST_GAP: f32 = 120.0;
const FARTHEST_NEXT: f32 = 240.0;
const SLACK: f32 = 2.0;

const SCROLLS: &str = "put what is longer than the window in a `scroll`, as each `page` does";

pub(crate) fn judge(screen: &Screen, findings: &mut Vec<Finding>) {
    findings.extend(written_under_keyboard(screen));
    findings.extend(next_under_keyboard(screen));
    for (at, access, seen) in screen.controls() {
        let found =
            partly_outside(screen, at, access).or_else(|| covered(screen, at, access, seen));
        findings.extend(found);
    }
    for (at, around, _) in screen.seen() {
        findings.extend(goes_on_outside(screen, at, around));
    }
}

fn focused_field(screen: &Screen) -> Option<(usize, &Access, Rect)> {
    let is_focused = |(_, access, _): &(usize, &Access, Rect)| {
        access.field.is_some_and(|field| field.selection.is_some())
    };
    screen.controls().find(is_focused)
}

fn written_under_keyboard(screen: &Screen) -> Option<Finding> {
    let top = screen.keyboard?;
    let (at, access, _) = focused_field(screen)?;
    let caret = screen.elements[at].caret?;
    let hidden = caret.y + caret.h - top;
    let is_in_field = holds(screen.elements[at].frame, caret, SLACK);
    let is_out_of_reach = is_in_field && hidden > SLACK && screen.travel(at, BOTTOM) < hidden;
    is_out_of_reach.then(|| {
        let name = quoted(&access.label);
        screen.finding(
            Rule::OutOfReach,
            (at, caret),
            format!("the keyboard covers what is written in {name}"),
            "end what is around it at the keyboard, with `.padding_edges(safe_area)`, or put it in a \
             `page`",
        )
    })
}

// The first button after the field, which somebody goes on to. Tabs stay under the keyboard.
fn next_under_keyboard(screen: &Screen) -> Option<Finding> {
    let top = screen.keyboard?;
    let (field, _, field_frame) = focused_field(screen)?;
    let mut after = screen.controls().filter(|(at, ..)| *at > field);
    let (at, access, frame) = after.find(|(_, access, _)| access.field.is_none())?;
    let is_beside_picked = screen
        .controls()
        .any(|(_, other, place)| other.state.selected && (place.y - frame.y).abs() < 1.0);
    let open = Rect::new(0.0, 0.0, screen.window.w, top);
    let is_hidden = part_in(frame, open) < LEAST_SEEN;
    let is_near = frame.y - field_frame.y < FARTHEST_NEXT;
    let is_stuck = screen.travel(at, BOTTOM) < 1.0;
    (is_hidden && is_near && is_stuck && !is_beside_picked).then(|| {
        let name = quoted(&access.label);
        screen.finding(
            Rule::OutOfReach,
            (at, frame),
            format!("{name} is under the keyboard, and nothing scrolls to it"),
            "make the screen a `page`, or put it in a `scroll` with `.padding_edges(safe_area)`",
        )
    })
}

fn partly_outside(screen: &Screen, at: usize, access: &Access) -> Option<Finding> {
    let frame = screen.elements[at].frame;
    let shown = content(screen, at).map(|it| it.frame).reduce(Rect::union);
    let past = crate::screen::past(screen.window, frame);
    let (side, by) = past
        .into_iter()
        .enumerate()
        .max_by(|one, other| one.1.total_cmp(&other.1))?;
    let is_hidden = part_in(shown.unwrap_or(frame), screen.window) < LEAST_SEEN && by > SLACK;
    (is_hidden && screen.travel(at, side) < 1.0).then(|| {
        let name = quoted(&access.label);
        screen.finding(
            Rule::OutOfReach,
            (at, frame),
            format!(
                "{name} is past the {} of the window, and nothing scrolls to it",
                SIDES[side]
            ),
            if side == BOTTOM || side == TOP {
                SCROLLS
            } else {
                "let what is in the line wrap with `.wrap()`, or put it in a `horizontal_scroll`"
            },
        )
    })
}

fn covered(screen: &Screen, at: usize, access: &Access, seen: Rect) -> Option<Finding> {
    let over = *screen.covers.get(&at)?;
    let cover = &screen.elements[over];
    let is_part = screen.is_within(over, at)
        || screen.is_within(at, over)
        || holds(screen.elements[at].frame, cover.frame, 1.0);
    let is_unseen = !cover.looks.is_box && cover.looks.lines.is_empty();
    let is_in_other_tree = screen.outward(at).last() != screen.outward(over).last();
    let is_on_purpose =
        is_unseen && !cover.hears.is_empty() || is_in_other_tree || screen.is_most(cover.frame);
    let is_low = center_of(cover.frame)[1] > screen.window.h / 2.0;
    let away = if is_low { BOTTOM } else { TOP };
    let is_moved_apart = screen.mover(at) != screen.mover(over) && screen.travel(at, away) >= 1.0;
    (!is_part && !is_moved_apart && !is_on_purpose).then(|| {
        let name = quoted(&access.label);
        screen.finding(
            Rule::OutOfReach,
            (over, seen),
            format!("this is over {name}, and takes the touches that are meant for it"),
            "put it beside, or let touches through it with `.hit_test(HitTest::Nothing)`",
        )
    })
}

fn content(screen: &Screen, at: usize) -> impl Iterator<Item = &Inspected> {
    let inside = &screen.elements[screen.with_all_inside(at)];
    inside.iter().filter(|element| {
        let is_leaf = matches!(element.kind, "image" | "canvas" | "field");
        is_leaf || !element.looks.lines.is_empty()
    })
}

// Only what follows what is seen. A sheet that waits below the window is not in the flow of the others.
fn goes_on_outside(screen: &Screen, at: usize, around: &Inspected) -> Option<Finding> {
    let side = match around.kind {
        "column" => BOTTOM,
        "row" => RIGHT,
        _ => return None,
    };
    let ends = |rect: Rect| match side {
        BOTTOM => (rect.y, rect.y + rect.h),
        _ => (rect.x, rect.x + rect.w),
    };
    let (_, limit) = ends(screen.window);
    let children = screen.children(at);
    let in_flow = children.filter(|it| !screen.elements[*it].is_absolute);
    let mut last = None;
    for child in in_flow.filter(|child| content(screen, *child).next().is_some()) {
        let (start, end) = ends(screen.elements[child].frame);
        if start < limit - 1.0 {
            last = Some(end);
            continue;
        }
        let is_next = last.is_some_and(|last| start - last < LARGEST_GAP);
        if !is_next || screen.travel(child, side) >= 1.0 {
            return None;
        }
        let Rect { x, y, w, h } = around.frame.intersection(screen.window)?;
        return Some(screen.finding(
            Rule::OutOfReach,
            (at, Rect::new(x, y, w, h)),
            format!(
                "what is in this goes on past the {} of the window, and nothing scrolls to it",
                SIDES[side]
            ),
            if side == BOTTOM {
                SCROLLS
            } else {
                "let it wrap with `.wrap()`, or put it in a `horizontal_scroll`"
            },
        ));
    }
    None
}

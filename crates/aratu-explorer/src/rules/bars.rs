//! What is under the bars of the system, or beside what a phone on its side has there.

use aratu_ui::Rect;

use crate::finding::{Finding, Rule};
use crate::screen::{BOTTOM, LEFT, RIGHT, SIDES, Screen, TOP, center_of, part_in, quoted};

const MOST_HIDDEN: f32 = 0.4;
const SLACK: f32 = 2.0;
const PART_THAT_MAY_BE_TOUCHED: f32 = 0.3;

pub(crate) fn judge(screen: &Screen, findings: &mut Vec<Finding>) {
    for (at, text, _) in screen.texts() {
        let lines = text.looks.lines.iter();
        let mut seen = lines.filter_map(|line| line.ink.intersection(text.in_sight?));
        let found = seen.find_map(|ink| {
            let side = side_of_text(screen, ink)?;
            (screen.travel(at, side) < 1.0).then_some((ink, side))
        });
        let is_own = screen.control_around(at).is_none();
        findings.extend(
            found
                .filter(|_| is_own)
                .map(|(ink, side)| under_bar(screen, (at, ink), side, &screen.name(at))),
        );
    }
    for (at, access, seen) in screen.controls() {
        let side = side_of_control(screen, seen).filter(|side| screen.travel(at, *side) < 1.0);
        findings
            .extend(side.map(|side| under_bar(screen, (at, seen), side, &quoted(&access.label))));
    }
}

fn side_of_text(screen: &Screen, ink: Rect) -> Option<usize> {
    let (window, bars) = (screen.window, screen.bars);
    let [_, middle] = center_of(ink);
    let clear = |bar: f32| bar * (1.0 - PART_THAT_MAY_BE_TOUCHED);
    let is_under = [
        ink.x < clear(bars.left),
        middle < bars.top - SLACK,
        ink.x + ink.w > window.w - clear(bars.right),
        middle > window.h - clear(bars.bottom),
    ];
    let is_inside = window.contains(ink.x.max(0.0), middle);
    let bar = [bars.left, bars.top, bars.right, bars.bottom];
    (LEFT..=BOTTOM).find(|side| is_inside && bar[*side] > 0.0 && is_under[*side])
}

fn side_of_control(screen: &Screen, seen: Rect) -> Option<usize> {
    let (Rect { w, h, .. }, bars) = (screen.window, screen.bars);
    let areas = [
        (LEFT, Rect::new(0.0, 0.0, bars.left, h)),
        (TOP, Rect::new(0.0, 0.0, w, bars.top)),
        (RIGHT, Rect::new(w - bars.right, 0.0, bars.right, h)),
        (BOTTOM, Rect::new(0.0, h - bars.bottom, w, bars.bottom)),
    ];
    let mut hidden = areas
        .into_iter()
        .filter(|(_, area)| part_in(seen, *area) > MOST_HIDDEN);
    hidden.next().map(|(side, _)| side)
}

fn under_bar(screen: &Screen, there: (usize, Rect), side: usize, name: &str) -> Finding {
    let what = match side {
        TOP => "is under the status bar",
        BOTTOM => "is under the bar at the bottom of the phone",
        _ => "is under what a phone on its side has there",
    };
    let side = SIDES[side];
    screen.finding(
        Rule::UnderBars,
        there,
        format!("{name} {what}, at the {side}"),
        "make the screen a `page`, or give what is around it `.padding_edges(safe_area)`",
    )
}

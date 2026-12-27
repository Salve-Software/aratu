//! Goes to the end of what scrolls, with a finger.

use aratu_ui::{Inspected, Rect};

use crate::exploration::{Exploration, Reached};
use crate::finding::{Finding, Rule};
use crate::phone::Phone;
use crate::report::{Found, Proof};
use crate::screen::Screen;
use crate::session::Session;
use crate::step::Step;

const FLINGS_TO_THE_END: usize = 6;
const LEAST_LEFT: f64 = 1.0;
const LEAST_PAST_END: f32 = 16.0;
const INSIDE: f32 = 8.0;
const LEAST_TO_DRAG: f32 = 80.0;
// Something in the middle may take the finger for itself, as a chart does.
const WHERE_TO_DRAG: [f32; 2] = [0.5, 0.01];

impl Exploration {
    pub(crate) fn look_at_end(
        &mut self,
        session: &mut Session,
        phone: Phone,
        first: &Screen,
    ) -> Reached<()> {
        let left = |screen: &Screen| {
            let (at, view) = find_end(screen)?;
            let ways = &screen.elements[at].scroll.as_ref()?.ways;
            let way = ways.iter().find(|way| !way.horizontal)?;
            let left = way.extent - way.scrolled;
            (left >= LEAST_LEFT).then_some((left, view))
        };
        let bottom = first.keyboard.unwrap_or(first.window.h);
        let has_room = |view: &Rect| view.h.min(bottom - view.y) >= LEAST_TO_DRAG;
        let Some((mut before, _)) = left(first).filter(|(_, view)| has_room(view)) else {
            return Ok(());
        };
        let mut has_moved = false;
        for across in WHERE_TO_DRAG {
            for _ in 0..FLINGS_TO_THE_END {
                let screen = self.read(session)?;
                let Some((_, Rect { x, y, w, h })) = left(&screen) else {
                    return self.judge(session, &screen, phone, false);
                };
                let [x, end] = [x + w * across, (y + h).min(bottom) - INSIDE];
                self.take(session, &Step::Fling([x, end], [x, y + INSIDE]))?;
                let screen = self.read(session)?;
                let now = left(&screen).map_or(0.0, |(left, _)| left);
                let is_moved = now < before - LEAST_LEFT;
                (has_moved, before) = (has_moved || is_moved, now);
                if !is_moved {
                    break;
                }
            }
            if has_moved {
                break;
            }
        }
        let screen = self.read(session)?;
        if !has_moved && let Some(finding) = is_stuck(&screen) {
            let way = session.way.clone();
            self.note(Found::new(finding, phone, way, Proof::Stuck));
        }
        self.judge(session, &screen, phone, false)
    }
}

fn find_end(screen: &Screen) -> Option<(usize, Rect)> {
    let down = screen.seen().filter(|(_, element, _)| {
        let scroll = element.scroll.as_ref().filter(|scroll| !scroll.is_locked);
        scroll.is_some_and(|scroll| scroll.ways.iter().any(|way| !way.horizontal))
    });
    let area = |(_, _, seen): &(usize, &Inspected, Rect)| seen.w * seen.h;
    let largest = down.max_by(|one, other| area(one).total_cmp(&area(other)));
    largest.map(|(at, _, seen)| (at, seen))
}

pub(crate) fn is_stuck(screen: &Screen) -> Option<Finding> {
    let (at, Rect { x, y, w, h }) = find_end(screen)?;
    let ways = &screen.elements[at].scroll.as_ref()?.ways;
    let way = ways.iter().find(|way| !way.horizontal)?;
    let past = (way.extent - way.scrolled) as f32;
    (past >= LEAST_PAST_END).then(|| {
        screen.finding(
            Rule::OutOfReach,
            (at, Rect::new(x, y, w, h)),
            format!("this goes on for {past:.0} points more, and a finger does not scroll it"),
            "something in it or over it takes the drags: give that a smaller place, or let it hear \
             another axis",
        )
    })
}

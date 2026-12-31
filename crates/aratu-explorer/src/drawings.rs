//! Canvases that a screen reader has a name for, and on which nothing is ever drawn.

use std::collections::BTreeMap;

use aratu_ui::{Gesture, is_of_app};

use crate::finding::{Finding, Rule};
use crate::phone::Phone;
use crate::report::{Found, Proof};
use crate::screen::{Screen, quoted};
use crate::session::Way;
use crate::shape::{Line, line_of};

const LEAST_SIDE: f32 = 24.0;

#[derive(Debug, Default)]
pub(crate) struct Drawings {
    by_line: BTreeMap<Line, Canvas>,
}

#[derive(Debug)]
struct Canvas {
    label: String,
    is_drawn: bool,
    waits_for_finger: bool,
    finding: Finding,
    way: Way,
}

fn named(screen: &Screen) -> impl Iterator<Item = (usize, &str, bool)> {
    let canvases = screen.seen().filter(|(_, element, seen)| {
        element.kind == "canvas" && seen.w >= LEAST_SIDE && seen.h >= LEAST_SIDE
    });
    canvases.filter_map(|(at, element, _)| {
        let label = &screen.access(at)?.label;
        (!label.is_empty()).then_some((at, label.as_str(), element.looks.is_drawn))
    })
}

// A day of a calendar may have nothing on it, and what a control draws is not for the app to repair.
fn is_by_the_app(screen: &Screen, at: usize) -> bool {
    let source = screen.elements[at].source;
    source.is_some_and(|source| is_of_app(source.file()))
}

pub(crate) fn is_drawn_in(screen: &Screen, label: &str) -> Option<bool> {
    let mut canvases = named(screen);
    canvases.find_map(|(_, name, is_drawn)| (name == label).then_some(is_drawn))
}

fn finding_of(screen: &Screen, at: usize, label: &str) -> Finding {
    screen.finding(
        Rule::NothingToSee,
        (at, screen.elements[at].frame),
        format!(
            "a screen reader says that {} is here, and nothing is drawn in it",
            quoted(label)
        ),
        "look at where the function of the `canvas` ends early, and for places that are not numbers",
    )
}

impl Drawings {
    pub(crate) fn see(&mut self, screen: &Screen, way: &Way) {
        for (at, label, is_drawn) in named(screen).filter(|(at, ..)| is_by_the_app(screen, *at)) {
            let canvas = self.by_line.entry(line_of(screen, at));
            let canvas = canvas.or_insert_with(|| {
                let hears = &screen.elements[at].hears;
                let is_of_finger = |it: &Gesture| matches!(it, Gesture::Touch | Gesture::Pan(_));
                Canvas {
                    label: label.to_owned(),
                    is_drawn,
                    waits_for_finger: hears.iter().any(is_of_finger),
                    finding: finding_of(screen, at, label),
                    way: way.clone(),
                }
            });
            canvas.is_drawn |= is_drawn;
        }
    }

    pub(crate) fn touch(&mut self, line: Line, way: &Way) {
        if let Some(canvas) = self.by_line.get_mut(&line)
            && std::mem::take(&mut canvas.waits_for_finger)
        {
            canvas.way = way.clone();
        }
    }

    pub(crate) fn blank(&self) -> Vec<Found> {
        let all = self.by_line.values();
        let blank = all.filter(|canvas| !canvas.is_drawn && !canvas.waits_for_finger);
        let found = blank.map(|canvas| {
            let proof = Proof::Blank(canvas.label.clone());
            Found::new(
                canvas.finding.clone(),
                Phone::Usual,
                canvas.way.clone(),
                proof,
            )
        });
        found.collect()
    }
}

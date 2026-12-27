//! What can be done on a screen.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use aratu_ui::{Access, Gesture, PanAxis, Rect, Role};

use crate::conditions::Conditions;
use crate::screen::{Screen, center_of};
use crate::shape::{Line, NOWHERE, line_of};
use crate::step::{Step, Target};

// Numbers go in a field for a name as well as in one for a count.
const WORDS_FOR_ANY_FIELD: [&str; 5] = ["12", "31", "48", "65", "73"];
const HARD_TEXTS: [&str; 11] = [
    "Put on sunscreen, twenty minutes before leaving and again every two hours after that",
    "Ana",
    "שלום לכל הדייגים",
    "2147483647",
    "🦀",
    "0",
    "-1",
    "7",
    "40",
    " ",
    "Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft",
];
const MANY: usize = 12;
const EDGE: f32 = 8.0;
const PART_KEPT: f32 = 0.2;
const DRAG: f32 = 160.0;
const SECONDS_TO_WAIT: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    Fill,
    Tap,
    Scroll,
    Act,
    Submit,
    Write,
    Back,
    Gesture,
    Wait,
    End,
    LoseNetwork,
    LeaveAndReturn,
}

#[derive(Clone, Debug)]
pub(crate) struct Choice {
    pub(crate) kind: Kind,
    pub(crate) rank: usize,
    pub(crate) line: Line,
    pub(crate) steps: Vec<Step>,
}

impl Choice {
    pub(crate) fn id(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.kind.hash(&mut hasher);
        for step in &self.steps {
            step.note_in(&mut hasher);
        }
        hasher.finish()
    }
}

type Heard = (usize, Rect, Gesture);

struct Chooser<'a> {
    screen: &'a Screen,
    choices: Vec<Choice>,
}

pub(crate) fn choices_on(screen: &Screen) -> Vec<Choice> {
    let mut chooser = Chooser {
        screen,
        choices: Vec::new(),
    };
    chooser.add_controls();
    chooser.add_links();
    chooser.add_fields();
    chooser.add_scrolls();
    chooser.add_gestures();
    chooser.add_anywhere();
    chooser.choices
}

impl Chooser<'_> {
    fn add(&mut self, kind: Kind, rank: usize, line: Line, steps: impl Into<Vec<Step>>) {
        let steps = steps.into();
        self.choices.push(Choice {
            kind,
            rank,
            line,
            steps,
        });
    }

    fn target(&self, access: &Access) -> Target {
        let mut read = self.screen.read.iter();
        let at = read.position(|other| other.id == access.id);
        Target::of(&self.screen.read, at.expect("one that is read"))
    }

    fn add_controls(&mut self) {
        let screen = self.screen;
        for (at, access, _) in screen.controls() {
            let (line, target) = (line_of(screen, at), self.target(access));
            if access.state.disabled {
                continue;
            }
            for action in &access.actions {
                self.add(
                    Kind::Act,
                    0,
                    line,
                    [Step::Act(target.clone(), action.clone())],
                );
            }
            if access.state.adjustable {
                for is_up in [true, false] {
                    self.add(Kind::Act, 0, line, [Step::Adjust(target.clone(), is_up)]);
                }
            }
            if screen.hears_tap(at) || access.role == Role::TextField {
                self.add(Kind::Tap, 0, line, [Step::Tap(target)]);
            }
        }
    }

    fn add_links(&mut self) {
        let ids: BTreeSet<u64> = self.screen.elements.iter().map(|it| it.id).collect();
        for access in &self.screen.read {
            if access.role == Role::Button && !ids.contains(&access.id) {
                self.add(Kind::Tap, 0, NOWHERE, [Step::Tap(self.target(access))]);
            }
        }
    }

    fn add_fields(&mut self) {
        let is_open = |(_, access, _): &(usize, &Access, Rect)| !access.state.disabled;
        let open: Vec<(usize, &Access, Rect)> = self.screen.controls().filter(is_open).collect();
        let is_field = |(_, access, _): &&(usize, &Access, Rect)| access.role == Role::TextField;
        let fields: Vec<_> = open.iter().filter(is_field).collect();
        let Some(last) = open.iter().rposition(|it| is_field(&it)) else {
            return;
        };
        let submit = open[last..]
            .iter()
            .find(|(_, access, _)| access.role == Role::Button);
        let submit = submit.map(|(_, access, _)| self.target(access));
        let empty: Vec<_> = fields
            .iter()
            .filter(|field| field.1.value.is_empty())
            .collect();
        let words = WORDS_FOR_ANY_FIELD.into_iter().cycle();
        let fill = empty.iter().zip(words).flat_map(|(field, word)| {
            let tap = Step::Tap(self.target(field.1));
            [tap, Step::Rewrite(word.into()), Step::HideKeyboard]
        });
        let fill: Vec<Step> = fill.collect();
        if !fill.is_empty() {
            self.add(Kind::Fill, 0, NOWHERE, fill);
        }
        for (at, access, _) in &fields {
            let are_others_full = empty.iter().all(|other| other.0 == *at);
            let there = (line_of(self.screen, *at), self.target(access));
            self.add_texts(
                there,
                submit.as_ref().filter(|_| are_others_full),
                are_others_full,
            );
        }
    }

    fn add_texts(&mut self, there: (Line, Target), submit: Option<&Target>, is_last: bool) {
        let (line, target) = there;
        let tap = || Step::Tap(target.clone());
        let texts = HARD_TEXTS.map(|text| Step::Rewrite(text.into()));
        let all: Vec<Step> = std::iter::once(tap()).chain(texts.clone()).collect();
        self.add(Kind::Write, 0, line, all);
        if !is_last {
            return;
        }
        let named = |number: usize| [tap(), Step::Rewrite(format!("Ana {number}")), Step::Enter];
        let many: Vec<Step> = (1..=MANY).flat_map(named).collect();
        self.add(Kind::Submit, 1, line, many);
        let by_button = submit.map(|submit| vec![Step::HideKeyboard, Step::Tap(submit.clone())]);
        let ends: Vec<Vec<Step>> = [vec![Step::Enter]].into_iter().chain(by_button).collect();
        let mut rank = 0;
        for text in texts {
            for end in &ends {
                let write = [tap(), text.clone()].into_iter().chain(end.clone());
                self.add(Kind::Submit, rank, line, write.collect::<Vec<_>>());
                rank += 1;
            }
        }
    }

    fn add_scrolls(&mut self) {
        let screen = self.screen;
        let bottom = screen.keyboard.unwrap_or(screen.window.h);
        for (at, element, seen) in screen.seen() {
            let Some(scroll) = element.scroll.as_ref().filter(|scroll| !scroll.is_locked) else {
                continue;
            };
            let line = line_of(screen, at);
            let Rect { x, y, w, .. } = seen;
            let h = (bottom - y).min(seen.h);
            for way in scroll
                .ways
                .iter()
                .filter(|way| way.extent > 0.0 || way.can_be_pulled)
            {
                let [start, end] = if way.horizontal {
                    [x + EDGE, x + w - EDGE].map(|end| [end, y + h / 2.0])
                } else {
                    [y + EDGE, y + h - EDGE].map(|end| [x + w / 2.0, end])
                };
                let page = [0, 1].map(|axis| start[axis] + (end[axis] - start[axis]) * PART_KEPT);
                let on = [Step::Fling(end, start), Step::Drag(end, page)];
                let back = [Step::Drag(start, end)];
                let is_long = way.extent > 0.0;
                let drags = on.into_iter().filter(|_| is_long).chain(back);
                for (rank, drag) in drags.enumerate() {
                    self.add(Kind::Scroll, rank, line, [drag]);
                }
            }
        }
    }

    // The first and the last that a line of code makes stand for all of them.
    fn add_gestures(&mut self) {
        let screen = self.screen;
        let mut by_line: BTreeMap<(Line, String), Vec<Heard>> = BTreeMap::new();
        for (at, element, seen) in screen.seen() {
            for gesture in &element.hears {
                let is_named_tap = *gesture == Gesture::Tap && screen.access(at).is_some();
                if !is_named_tap {
                    let key = (line_of(screen, at), format!("{gesture:?}"));
                    by_line.entry(key).or_default().push((at, seen, *gesture));
                }
            }
        }
        for ((line, _), all) in by_line {
            let ends = [all.first(), all.last().filter(|_| all.len() > 1)];
            for (rank, (at, seen, gesture)) in ends.into_iter().flatten().enumerate() {
                for step in self.steps_for(*at, *seen, *gesture) {
                    self.add(Kind::Gesture, rank, line, [step]);
                }
            }
        }
    }

    fn steps_for(&self, at: usize, seen: Rect, gesture: Gesture) -> Vec<Step> {
        let center @ [x, y] = center_of(seen);
        let Rect { w, h, .. } = self.screen.window;
        let to = |across: f32, down: f32| {
            let there = [x + across * DRAG, y + down * DRAG];
            [
                there[0].clamp(EDGE, w - EDGE),
                there[1].clamp(EDGE, h - EDGE),
            ]
        };
        let ways = |axis: PanAxis| match axis {
            PanAxis::Left => vec![to(-1.0, 0.0)],
            PanAxis::Right => vec![to(1.0, 0.0)],
            PanAxis::Up => vec![to(0.0, -1.0)],
            PanAxis::Down => vec![to(0.0, 1.0)],
            PanAxis::Horizontal => vec![to(-1.0, 0.0), to(1.0, 0.0)],
            PanAxis::Vertical => vec![to(0.0, -1.0), to(0.0, 1.0)],
            PanAxis::Any => vec![to(-1.0, 0.0), to(0.0, 1.0)],
        };
        let drags = |axis| {
            ways(axis)
                .into_iter()
                .map(|to| Step::Drag(center, to))
                .collect()
        };
        let target = self.screen.access(at).map(|access| self.target(access));
        let held = || Step::DragHeld(center, center);
        match gesture {
            Gesture::Tap => vec![Step::TapAt(center)],
            Gesture::DoubleTap => target.map(Step::DoubleTap).into_iter().collect(),
            Gesture::LongPress => vec![target.map_or_else(held, Step::Hold)],
            Gesture::Pan(axis) => drags(axis),
            Gesture::HeldPan => {
                let ways = ways(PanAxis::Vertical).into_iter();
                ways.map(|to| Step::DragHeld(center, to)).collect()
            }
            Gesture::InnerDrag => drags(PanAxis::Vertical),
            Gesture::Touch => drags(PanAxis::Horizontal),
            Gesture::Pinch => vec![Step::Pinch(center, [80.0, 200.0])],
            Gesture::Press
            | Gesture::PressOutside
            | Gesture::TouchWithin
            | Gesture::AccessibilityStep => Vec::new(),
        }
    }

    fn add_anywhere(&mut self) {
        let hide = self
            .screen
            .keyboard
            .map(|_| (Kind::Tap, Step::HideKeyboard));
        let others = [
            (Kind::Back, Step::Back),
            (Kind::Wait, Step::Wait(SECONDS_TO_WAIT)),
            (Kind::LoseNetwork, Step::Turn(Conditions::NoServer)),
            (Kind::LeaveAndReturn, Step::LeaveAndReturn),
            (Kind::End, Step::Relaunch),
        ];
        for (kind, step) in hide.into_iter().chain(others) {
            self.add(kind, 0, NOWHERE, [step]);
        }
    }
}

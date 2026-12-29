//! A screen as its user has it: the elements that are seen, and what a screen reader says of each.

use std::collections::BTreeMap;
use std::iter::successors;
use std::ops::Range;
use std::panic::Location;

use aratu_ui::{
    Access, Gesture, Headless, Insets, Inspected, PanAxis, Rect, Role, inspect_screen,
    is_over_another_screen, prefers_reduced_motion, system_bars, text_scale, touched_at, untrack,
    window_safe_area, window_size,
};

use crate::finding::{Finding, Place, Rule};

const LONGEST_NAME: usize = 40;
const LEAST_OPACITY: u8 = 16;
const MOST_OF_WINDOW: f32 = 0.6;
const PARTS_TO_TOUCH: [f32; 3] = [0.5, 0.2, 0.8];

pub(crate) const SIDES: [&str; 4] = ["left", "top", "right", "bottom"];
pub(crate) const LEFT: usize = 0;
pub(crate) const TOP: usize = 1;
pub(crate) const RIGHT: usize = 2;
pub(crate) const BOTTOM: usize = 3;

#[derive(Debug)]
pub(crate) struct Screen {
    pub(crate) window: Rect,
    pub(crate) bars: Insets,
    pub(crate) keyboard: Option<f32>,
    pub(crate) is_enlarged: bool,
    pub(crate) loops: Vec<&'static Location<'static>>,
    pub(crate) is_over_another: bool,
    pub(crate) elements: Vec<Inspected>,
    pub(crate) read: Vec<Access>,
    pub(crate) covers: BTreeMap<usize, usize>,
    read_by_id: BTreeMap<u64, usize>,
    ends: Vec<usize>,
}

pub(crate) fn past(outer: Rect, inner: Rect) -> [f32; 4] {
    [
        outer.x - inner.x,
        outer.y - inner.y,
        inner.x + inner.w - outer.x - outer.w,
        inner.y + inner.h - outer.y - outer.h,
    ]
}

pub(crate) fn holds(outer: Rect, inner: Rect, slack: f32) -> bool {
    past(outer, inner).into_iter().all(|by| by <= slack)
}

pub(crate) fn center_of(rect: Rect) -> [f32; 2] {
    [rect.x + rect.w / 2.0, rect.y + rect.h / 2.0]
}

pub(crate) fn part_in(rect: Rect, area: Rect) -> f32 {
    let shared = rect.intersection(area);
    shared.map_or(0.0, |shared| {
        shared.w * shared.h / (rect.w * rect.h).max(1.0)
    })
}

pub(crate) fn is_control(access: &Access) -> bool {
    access.role.takes_taps() || access.role == Role::TextField || access.state.adjustable
}

// A drag of the whole window goes back or closes it, and brings nothing in.
fn drags(gesture: Gesture, is_across: bool, is_window: bool) -> bool {
    match gesture {
        Gesture::Pan(PanAxis::Any) | Gesture::Pinch | Gesture::Touch => true,
        Gesture::Pan(PanAxis::Horizontal | PanAxis::Left | PanAxis::Right) => {
            is_across && !is_window
        }
        Gesture::Pan(PanAxis::Vertical | PanAxis::Up | PanAxis::Down) => !is_across && !is_window,
        _ => false,
    }
}

fn is_of_framework(file: &str) -> bool {
    let mut folders = file.split(['/', '\\']);
    folders.any(|folder| folder.starts_with("aratu-")) && folders.next() == Some("src")
}

pub(crate) fn is_of_app(file: &str) -> bool {
    let is_of_library = ["/rustc/", "/.cargo/registry/", "/library/"];
    !is_of_library.iter().any(|folder| file.contains(folder)) && !is_of_framework(file)
}

fn ends_of(elements: &[Inspected]) -> Vec<usize> {
    let mut ends: Vec<usize> = (1..=elements.len()).collect();
    for at in (0..elements.len()).rev() {
        if let Some(parent) = elements[at].parent {
            ends[parent] = ends[parent].max(ends[at]);
        }
    }
    ends
}

impl Screen {
    pub(crate) fn of(app: &Headless) -> Self {
        let [width, height] = window_size();
        let (bars, covered) = (system_bars(), window_safe_area());
        let read = app.elements();
        let ids = read.iter().enumerate().map(|(at, access)| (access.id, at));
        let mut elements = inspect_screen(app.scene());
        for element in &mut elements {
            let lines = &mut element.looks.lines;
            lines.retain(|line| line.color.is_none_or(|color| color.0[3] >= LEAST_OPACITY));
        }
        let mut screen = Self {
            window: Rect::new(0.0, 0.0, width, height),
            bars,
            keyboard: (covered.bottom > bars.bottom).then_some(height - covered.bottom),
            is_enlarged: untrack(text_scale) > 1.0,
            loops: if untrack(prefers_reduced_motion) {
                app.unknown_loops()
            } else {
                Vec::new()
            },
            is_over_another: is_over_another_screen(),
            elements,
            covers: BTreeMap::new(),
            read_by_id: ids.collect(),
            read,
            ends: Vec::new(),
        };
        screen.ends = ends_of(&screen.elements);
        screen.covers = screen.find_covers(app);
        screen
    }

    fn find_covers(&self, app: &Headless) -> BTreeMap<usize, usize> {
        let ids = self.elements.iter().enumerate();
        let by_id: BTreeMap<u64, usize> = ids.map(|(at, element)| (element.id, at)).collect();
        let open = Rect {
            h: self.keyboard.unwrap_or(self.window.h),
            ..self.window
        };
        let covered = self.controls().filter_map(|(at, access, seen)| {
            let is_open = !access.state.disabled && self.hears_tap(at);
            let Rect { x, y, w, h } = seen.intersection(open).filter(|_| is_open)?;
            let points = PARTS_TO_TOUCH
                .into_iter()
                .flat_map(|down| PARTS_TO_TOUCH.map(|across| [x + w * across, y + h * down]));
            let found = points.filter_map(|point| touched_at(app.scene(), point));
            let mut found = found.filter_map(|id| by_id.get(&id).copied());
            let is_own = |found: usize| self.is_within(found, at) || self.is_within(at, found);
            let cover = found.next().filter(|first| !is_own(*first))?;
            (!found.any(is_own)).then_some((at, cover))
        });
        covered.collect()
    }

    pub(crate) fn outward(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        successors(Some(at), |at| self.elements[*at].parent)
    }

    pub(crate) fn with_all_inside(&self, at: usize) -> Range<usize> {
        at..self.ends[at]
    }

    pub(crate) fn children(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        let end = self.ends[at];
        let first = Some(at + 1).filter(|first| *first < end);
        successors(first, move |child| {
            Some(self.ends[*child]).filter(|next| *next < end)
        })
    }

    pub(crate) fn is_within(&self, at: usize, outer: usize) -> bool {
        self.with_all_inside(outer).contains(&at)
    }

    pub(crate) fn part_seen(&self, at: usize) -> Option<Rect> {
        let element = &self.elements[at];
        let seen = element.in_sight?.intersection(self.window)?;
        let is_seen = !element.is_behind_modal && seen.w > 0.0 && seen.h > 0.0;
        is_seen.then_some(seen)
    }

    pub(crate) fn seen(&self) -> impl Iterator<Item = (usize, &Inspected, Rect)> {
        let elements = self.elements.iter().enumerate();
        elements.filter_map(|(at, element)| Some((at, element, self.part_seen(at)?)))
    }

    pub(crate) fn texts(&self) -> impl Iterator<Item = (usize, &Inspected, Rect)> {
        self.seen().filter(|(_, it, _)| !it.looks.lines.is_empty())
    }

    pub(crate) fn access(&self, at: usize) -> Option<&Access> {
        let place = self.read_by_id.get(&self.elements[at].id)?;
        Some(&self.read[*place])
    }

    pub(crate) fn controls(&self) -> impl Iterator<Item = (usize, &Access, Rect)> {
        self.seen().filter_map(|(at, _, seen)| {
            let access = self.access(at).filter(|access| is_control(access))?;
            Some((at, access, seen))
        })
    }

    pub(crate) fn control_around(&self, at: usize) -> Option<(usize, &Access)> {
        self.outward(at).find_map(|at| {
            let access = self.access(at).filter(|access| is_control(access))?;
            Some((at, access))
        })
    }

    // How far a finger can still bring in what is past this side. What it drags goes anywhere.
    pub(crate) fn travel(&self, at: usize, side: usize) -> f32 {
        let is_across = side == LEFT || side == RIGHT;
        let is_dragged = |at: usize| {
            let Inspected { hears, frame, .. } = &self.elements[at];
            let is_window = self.is_most(*frame);
            hears.iter().any(|it| drags(*it, is_across, is_window))
        };
        if self.outward(at).any(is_dragged) {
            return f32::INFINITY;
        }
        let around = self.outward(at).skip(1);
        let scrolls = around.filter_map(|at| self.elements[at].scroll.as_ref());
        let ways = scrolls.flat_map(|scroll| &scroll.ways);
        let along = ways.filter(|way| way.horizontal == is_across);
        let left = along.map(|way| {
            let is_behind = (side < RIGHT) != (is_across && way.is_mirrored);
            if is_behind {
                way.scrolled
            } else {
                way.extent - way.scrolled
            }
        });
        left.sum::<f64>() as f32
    }

    pub(crate) fn scrolls_or_zooms(&self, at: usize) -> bool {
        let Inspected { scroll, hears, .. } = &self.elements[at];
        scroll.is_some() || hears.contains(&Gesture::Pinch)
    }

    // What scrolls or zooms with this in it.
    pub(crate) fn mover(&self, at: usize) -> Option<usize> {
        let mut around = self.outward(at).skip(1);
        around.find(|around| self.scrolls_or_zooms(*around))
    }

    pub(crate) fn is_covered(&self, at: usize, [x, y]: [f32; 2]) -> bool {
        let level = self.elements[at].looks.level;
        self.elements.iter().any(|over| {
            let hides = over.looks.may_hide && over.looks.level > level;
            hides && over.in_sight.is_some_and(|seen| seen.contains(x, y))
        })
    }

    pub(crate) fn has_material(&self) -> bool {
        self.elements.iter().any(|it| it.kind == "material")
    }

    pub(crate) fn has_overlay(&self) -> bool {
        self.texts()
            .any(|(at, ..)| self.outward(at).last() != Some(0))
    }

    pub(crate) fn is_most(&self, area: Rect) -> bool {
        let seen = area.intersection(self.window);
        let whole = self.window.w * self.window.h;
        seen.is_some_and(|seen| seen.w * seen.h > whole * MOST_OF_WINDOW)
    }

    pub(crate) fn hears_tap(&self, at: usize) -> bool {
        self.elements[at].hears.contains(&Gesture::Tap)
    }

    pub(crate) fn source(&self, at: usize) -> Option<&'static Location<'static>> {
        let mut sources = self.outward(at).filter_map(|at| self.elements[at].source);
        sources.find(|source| is_of_app(source.file()))
    }

    pub(crate) fn name(&self, at: usize) -> String {
        let text = self.elements[at].text.trim();
        if !text.is_empty() {
            return quoted(text);
        }
        match self.access(at).or(self.control_around(at).map(|it| it.1)) {
            Some(access) if self.access(at).is_some() => quoted(&access.label),
            Some(access) => format!("the icon of {}", quoted(&access.label)),
            None => "an icon".into(),
        }
    }

    pub(crate) fn finding(
        &self,
        rule: Rule,
        (at, frame): (usize, Rect),
        problem: String,
        help: impl Into<String>,
    ) -> Finding {
        Finding {
            rule,
            problem,
            help: help.into(),
            frame,
            place: self.source(at).map(Place::from),
        }
    }
}

pub(crate) fn quoted(text: &str) -> String {
    let first = text.lines().next().unwrap_or_default();
    let is_short = first.chars().count() <= LONGEST_NAME && first.len() == text.len();
    if is_short {
        return format!("“{first}”");
    }
    let start: String = first.chars().take(LONGEST_NAME - 1).collect();
    format!("“{}…”", start.trim_end())
}

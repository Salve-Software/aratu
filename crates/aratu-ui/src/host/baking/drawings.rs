//! Drawings that a signal changes while it also moves something. The compositor draws those made of plain
//! shapes. With others it plays the tracks until one of them changes, and then all follows the frames.

use std::rc::{Rc, Weak};

use aratu_reactive::{Effect, untrack};
use aratu_scene::ShapeTracks;

use super::plan::{Plan, steps_to_play};
use super::shapes::{Recorder, plain_shapes_in};
use super::{Course, MAX_BAKED_STEPS};
use crate::canvas::Sketch;
use crate::element::live_drawing::LiveDrawing;
use crate::host::bindings::{DRAWS, only_draws};
use crate::host::{Host, read, with};

const FEWEST_STEPS_ASLEEP: u32 = 60;
const MOST_READ_AHEAD: u32 = 4_000;
const MOST_READ_AS_A_SCROLL_BEGINS: u32 = 1_200;
pub(super) const NEVER: u32 = u32::MAX;

#[cfg(test)]
thread_local! {
    pub(crate) static DRAWS_SHAPES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct Watched {
    effect: Effect,
    node: usize,
    drawing: Weak<LiveDrawing>,
}

#[derive(Default)]
pub(crate) struct Drawings {
    watched: Vec<Watched>,
    in_tracks: Vec<usize>,
    without_a_picture: Vec<usize>,
}

// The step at which the app has to draw something anew, and what the compositor draws as shapes.
pub(super) struct Drawn {
    pub(super) at: u32,
    pub(super) recorders: Vec<Recorder>,
}

struct Drawing {
    node: usize,
    pane: Option<usize>,
    live: Rc<LiveDrawing>,
    changes_at: Option<u32>,
}

impl Drawings {
    pub(crate) fn watch(&mut self, effect: Effect, node: usize, drawing: Weak<LiveDrawing>) {
        self.watched
            .retain(|known| known.drawing.strong_count() > 0);
        self.watched.push(Watched {
            effect,
            node,
            drawing,
        });
    }

    pub(super) fn set_played(&mut self, nodes: Vec<usize>) {
        self.in_tracks = nodes;
    }

    pub(crate) fn forget(&mut self, node: usize) {
        self.in_tracks.retain(|own| *own != node);
        self.without_a_picture.retain(|own| *own != node);
    }
}

impl Host {
    fn draws_shapes(&self) -> bool {
        #[cfg(test)]
        if DRAWS_SHAPES.get() {
            return true;
        }
        self.waker.is_some() && aratu_shell::draws_shapes()
    }

    pub(crate) fn has_shapes_to_take_back(&self) -> bool {
        let Drawings {
            in_tracks,
            without_a_picture,
            ..
        } = &self.motions.drawings;
        let has_shapes = !in_tracks.is_empty() || !without_a_picture.is_empty();
        LiveDrawing::are_any() && has_shapes && !self.draws_shapes()
    }

    pub(crate) fn ask_for_pictures_of_shapes(&mut self) {
        let without_a_picture = self.motions.drawings.without_a_picture.drain(..);
        self.pictures.changed.extend(without_a_picture);
    }

    pub(crate) fn shapes_in_place_of_a_picture(
        &mut self,
        node: usize,
        sketch: &Sketch,
    ) -> Option<ShapeTracks> {
        let has_a_layer = self.panes.moved.get(node).is_some();
        let shapes = (has_a_layer && self.draws_shapes()).then(|| plain_shapes_in(sketch));
        let shapes = shapes.flatten();
        let without_a_picture = &mut self.motions.drawings.without_a_picture;
        if shapes.is_none() {
            without_a_picture.retain(|own| *own != node);
        } else if !without_a_picture.contains(&node) {
            without_a_picture.push(node);
        }
        shapes
    }

    pub(crate) fn end_track_of_shapes(&mut self, node: usize) {
        let in_tracks = &mut self.motions.drawings.in_tracks;
        let own = in_tracks.iter().position(|own| *own == node);
        let Some(at) = own.filter(|_| LiveDrawing::are_any()) else {
            return;
        };
        in_tracks.swap_remove(at);
        if let Some(pane) = self.panes.moved.get(node) {
            self.panes.marks.ask_for_all_in(pane);
            self.pending.scroll = true;
        }
    }
}

impl Drawn {
    fn at(step: u32) -> Self {
        Self {
            at: step,
            recorders: Vec::new(),
        }
    }
}

pub(super) fn draw_what_was_played() {
    if !LiveDrawing::are_any() {
        return;
    }
    let drawings = read(|host| {
        let drawings = &host.motions.drawings;
        let is_played = |known: &&Watched| drawings.in_tracks.contains(&known.node);
        let own = drawings.watched.iter().filter(is_played);
        let own = own.filter_map(|known| Some((known.node, known.drawing.upgrade()?)));
        own.collect::<Vec<_>>()
    });
    for (node, drawing) in drawings {
        let source = untrack(|| (drawing.source)());
        with(|host| host.set_image(node, source));
    }
    with(|host| host.motions.drawings.in_tracks.clear());
}

fn drawings_of(courses: &[Course]) -> Vec<Drawing> {
    let readers = courses.iter().filter_map(|(signal, ..)| signal.readers());
    let drawing = readers.flatten().filter(|reader| reader.mark() == DRAWS);
    let drawing: Vec<Effect> = drawing.collect();
    if drawing.is_empty() {
        return Vec::new();
    }
    read(|host| {
        let known = host.motions.drawings.watched.iter();
        let own = known.filter(|known| drawing.contains(&known.effect));
        let found = own.filter_map(|known| {
            Some(Drawing {
                node: known.node,
                pane: host.panes.moved.get(known.node),
                live: known.drawing.upgrade()?,
                changes_at: None,
            })
        });
        found.collect()
    })
}

fn find_changes(courses: &[Course], drawings: &mut [Drawing]) {
    Plan::until(MAX_BAKED_STEPS - 1).look_ahead(courses, |step| {
        for drawing in &mut *drawings {
            if drawing.changes_at.is_none() && !(drawing.live.is_alike)() {
                drawing.changes_at = Some(step);
            }
        }
        drawings.iter().any(|drawing| drawing.changes_at.is_none())
    });
}

fn recorders_of(
    courses: &[Course],
    drawings: &[Drawing],
    is_scrolling: bool,
) -> Option<Vec<Recorder>> {
    if !read(Host::draws_shapes) {
        return None;
    }
    let (steps, most) = if is_scrolling {
        (MAX_BAKED_STEPS, MOST_READ_AS_A_SCROLL_BEGINS)
    } else {
        let turn = Plan::of_loops(courses).map(|plan| plan.last_step);
        let last = turn.unwrap_or_else(|| steps_to_play(courses, false));
        (last + 1, MOST_READ_AHEAD)
    };
    let changing = drawings
        .iter()
        .filter(|drawing| drawing.changes_at.is_some());
    if changing.clone().count() as u32 * steps > most {
        return None;
    }
    let recorders = changing.map(|drawing| {
        let place = (drawing.node, drawing.pane?);
        Recorder::of_plain_shapes(place, Rc::clone(&drawing.live), steps as usize)
    });
    untrack(|| recorders.collect())
}

// Returns `None` if the frames have to go on.
pub(super) fn leave_out_what_draws(courses: &mut Vec<Course>, is_scrolling: bool) -> Option<Drawn> {
    if !LiveDrawing::are_any() {
        return Some(Drawn::at(NEVER));
    }
    let mut drawings = drawings_of(courses);
    if drawings.is_empty() {
        return Some(Drawn::at(NEVER));
    }
    find_changes(courses, &mut drawings);
    let first = drawings
        .iter()
        .filter_map(|drawing| drawing.changes_at)
        .min();
    let Some(first) = first else {
        return Some(Drawn::at(MAX_BAKED_STEPS));
    };
    if let Some(recorders) = recorders_of(courses, &drawings, is_scrolling) {
        let at = NEVER;
        return Some(Drawn { at, recorders });
    }
    if first >= FEWEST_STEPS_ASLEEP {
        return Some(Drawn::at(first));
    }
    courses.retain(|(signal, ..)| !only_draws(*signal));
    drawings_of(courses).is_empty().then(|| Drawn::at(NEVER))
}

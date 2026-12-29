//! Shapes that a compositor draws without the app, also while they change along a track.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::Rgba;

// Only what gives shapes to a layer or a track changes it, so the linker finds it false in an app without
// them, and leaves out all that is asked for here.
static ARE_ANY: AtomicBool = AtomicBool::new(false);

/// A step of an outline, starting where the previous one ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutlineStep {
    Move([f32; 2]),
    Line([f32; 2]),
    Cubic([[f32; 2]; 3]),
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// What stays the same about a shape: it is filled, or a line goes along its outline.
#[derive(Clone, Debug, PartialEq)]
pub enum ShapeKind {
    Fill {
        is_even_odd: bool,
    },
    Line {
        cap: LineCap,
        join: LineJoin,
        miter: f32,
        dashes: Vec<f32>,
    },
}

/// A shape at one placement of a track, in the points of its layer. An empty outline shows nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeStep {
    pub outline: Arc<[OutlineStep]>,
    pub color: Rgba,
    pub width: f32,
    pub dash_offset: f32,
}

/// A shape, and what it looks like at each placement of a track.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeTrack {
    pub kind: ShapeKind,
    pub steps: Vec<ShapeStep>,
}

/// What is drawn along a track, the first at the back, and cut at the edges of a box in the corner of its
/// layer.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeTracks {
    pub room: [f32; 2],
    pub shapes: Vec<ShapeTrack>,
}

pub(crate) fn note_some() {
    ARE_ANY.store(true, Ordering::Relaxed);
}

pub(crate) fn are_any() -> bool {
    ARE_ANY.load(Ordering::Relaxed)
}

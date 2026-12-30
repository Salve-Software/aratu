//! The shapes of a layer, which Core Animation draws, also along a track while the app sleeps.

use std::cell::Cell;
use std::mem::discriminant;
use std::ptr;
use std::rc::Rc;
use std::time::Instant;

use aratu_scene::{
    Layer, LineCap, LineJoin, OutlineStep, Rgba, ShapeKind, ShapeStep, ShapeTrack, ShapeTracks,
};
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGMutablePath, CGPath};
use objc2_foundation::{NSArray, NSNumber};
use objc2_quartz_core::{
    CALayer, CAShapeLayer, kCAFillRuleEvenOdd, kCALineCapButt, kCALineCapRound, kCALineCapSquare,
    kCALineJoinBevel, kCALineJoinMiter, kCALineJoinRound,
};

use crate::boxes::{ColorCache, color_of};
use crate::rounding::{path_of, shape};
use crate::tracks::{self, Timing};

const PATH: &str = "path";
const FILL: &str = "fillColor";
const LINE: &str = "strokeColor";
const WIDTH: &str = "lineWidth";
const DASH_OFFSET: &str = "lineDashPhase";
const CHANGING: [&str; 5] = [PATH, FILL, LINE, WIDTH, DASH_OFFSET];
const LEAP_IN_TOLERANCES: f64 = 8.0;
const TIMES_THE_STEPS_AROUND: f64 = 4.0;

thread_local! {
    pub(crate) static ARE_DRAWN: Cell<bool> = const { Cell::new(false) };
}

/// Returns whether the shapes of a scene are drawn on this thread, as layers show the last one.
pub fn draws_shapes() -> bool {
    ARE_DRAWN.get()
}

#[derive(Default)]
pub(crate) struct Shapes(Option<Box<Room>>);

// A layer that cuts the shapes in it at its edges.
struct Room {
    layer: Retained<CALayer>,
    size: [f32; 2],
    shapes: Vec<(ShapeKind, Retained<CAShapeLayer>)>,
    is_playing: bool,
}

impl Room {
    fn of(tracks: &ShapeTracks, scale: f32) -> Self {
        let [width, height] = tracks.room.map(f64::from);
        let (origin, size) = (CGPoint { x: 0.0, y: 0.0 }, CGSize { width, height });
        let layer = CALayer::new();
        layer.setAnchorPoint(origin);
        layer.setBounds(CGRect { origin, size });
        layer.setMasksToBounds(true);
        let shapes = tracks.shapes.iter().map(|shape| {
            let node = node_of(&shape.kind, scale);
            layer.addSublayer(&node);
            (shape.kind.clone(), node)
        });
        Self {
            size: tracks.room,
            shapes: shapes.collect(),
            layer,
            is_playing: false,
        }
    }

    fn fits(&self, tracks: &ShapeTracks) -> bool {
        let own = self.shapes.iter().map(|(kind, _)| kind);
        self.size == tracks.room && own.eq(tracks.shapes.iter().map(|shape| &shape.kind))
    }
}

impl Shapes {
    pub(crate) fn are_shown(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn follow(
        &mut self,
        layer: &Layer,
        (container, height): (&CALayer, f64),
        colors: &mut ColorCache,
        scale: f32,
    ) {
        let tracks = layer.shapes();
        let is_another = |room: &mut Box<Room>| !tracks.is_some_and(|tracks| room.fits(tracks));
        if let Some(room) = self.0.take_if(is_another) {
            room.layer.removeFromSuperlayer();
        }
        let Some(tracks) = tracks else {
            return;
        };
        let room = (self.0).get_or_insert_with(|| {
            let room = Room::of(tracks, scale);
            room.layer.setZPosition(height);
            container.addSublayer(&room.layer);
            Box::new(room)
        });
        let track = layer.track_by(Instant::now);
        let track = track.filter(|track| track.shapes().is_some());
        let timing = track.map(|track| Timing::of(track, scale));
        for (shape, (_, node)) in tracks.shapes.iter().zip(&room.shapes) {
            if room.is_playing {
                tracks::remove(node, &CHANGING);
            }
            set_look(node, shape, colors);
            if let Some(timing) = timing {
                play(node, shape, timing);
            }
        }
        room.is_playing = timing.is_some();
    }
}

fn node_of(kind: &ShapeKind, scale: f32) -> Retained<CAShapeLayer> {
    let node = shape(scale);
    let ShapeKind::Line {
        cap,
        join,
        miter,
        dashes,
    } = kind
    else {
        if *kind == (ShapeKind::Fill { is_even_odd: true }) {
            // SAFETY: a constant string of QuartzCore.
            node.setFillRule(unsafe { kCAFillRuleEvenOdd });
        }
        return node;
    };
    node.setFillColor(None);
    node.setMiterLimit(f64::from(*miter));
    // SAFETY: constant strings of QuartzCore.
    unsafe {
        node.setLineCap(match cap {
            LineCap::Butt => kCALineCapButt,
            LineCap::Round => kCALineCapRound,
            LineCap::Square => kCALineCapSquare,
        });
        node.setLineJoin(match join {
            LineJoin::Miter => kCALineJoinMiter,
            LineJoin::Round => kCALineJoinRound,
            LineJoin::Bevel => kCALineJoinBevel,
        });
    }
    if !dashes.is_empty() {
        let dashes = dashes.iter().map(|dash| NSNumber::new_f32(*dash));
        let dashes: Vec<_> = dashes.collect();
        node.setLineDashPattern(Some(&NSArray::from_retained_slice(&dashes)));
    }
    node
}

fn set_look(node: &CAShapeLayer, of: &ShapeTrack, colors: &mut ColorCache) {
    let Some(last) = of.steps.last() else {
        return;
    };
    let color = Some(colors.get(last.color));
    node.setPath(Some(&path_along(&last.outline)));
    match &of.kind {
        ShapeKind::Fill { .. } => node.setFillColor(color),
        ShapeKind::Line { dashes, .. } => {
            node.setStrokeColor(color);
            node.setLineWidth(f64::from(last.width));
            if !dashes.is_empty() {
                node.setLineDashPhase(f64::from(last.dash_offset));
            }
        }
    }
}

fn play(node: &CAShapeLayer, of: &ShapeTrack, timing: Timing) {
    let steps = of.steps.iter();
    let outlines: Vec<&[OutlineStep]> = steps.clone().map(|step| &*step.outline).collect();
    play_outlines(node, &outlines, timing);
    let all: Vec<Rgba> = steps.map(|step| step.color).collect();
    let is_line = matches!(of.kind, ShapeKind::Line { .. });
    let colored = if is_line { LINE } else { FILL };
    let boxed = |color| tracks::to_object(&color_of(color));
    tracks::play_colors(node, colored, &all, boxed, timing);
    if is_line {
        let read = |read: fn(&ShapeStep) -> f32| of.steps.iter().map(read).collect::<Vec<_>>();
        tracks::play_widths(node, WIDTH, &read(|step| step.width), timing);
        tracks::play_widths(node, DASH_OFFSET, &read(|step| step.dash_offset), timing);
    }
}

fn play_outlines(node: &CAShapeLayer, outlines: &[&[OutlineStep]], timing: Timing) {
    if outlines.is_empty() {
        return;
    }
    let (way, lengths) = way_along(outlines, timing.tolerance());
    if lengths.iter().any(|length| *length != Some(0.0)) {
        let segments = tracks::fit_between(&way, &leaps_among(&lengths));
        let boxed = |outline| tracks::to_object(&path_along(outline));
        tracks::play_segments(node, PATH, outlines, &segments, boxed, timing);
    }
}

type Places = Rc<[f64]>;

// The places in each outline, in tolerances, and how far each step takes the farthest of them. `None` is a
// step to other commands.
fn way_along(outlines: &[&[OutlineStep]], tolerance: f64) -> (Vec<Places>, Vec<Option<f64>>) {
    let places_of = |outline: &[OutlineStep]| -> Places {
        let ends = ends_of(outline).into_iter();
        ends.map(|side| side / tolerance).collect()
    };
    let mut way = vec![places_of(outlines[0])];
    let lengths = outlines.windows(2).map(|pair| {
        let last = &way[way.len() - 1];
        let next = if ptr::eq(pair[0], pair[1]) {
            Rc::clone(last)
        } else {
            places_of(pair[1])
        };
        let sides = last.iter().zip(&*next);
        let farthest = sides.map(|(from, to)| (to - from).abs());
        let length = are_alike(pair[0], pair[1]).then(|| farthest.fold(0.0, f64::max));
        way.push(next);
        length
    });
    let lengths = lengths.collect();
    (way, lengths)
}

fn leaps_among(lengths: &[Option<f64>]) -> Vec<u32> {
    let beside = |at: Option<usize>| at.and_then(|at| *lengths.get(at)?).unwrap_or(0.0);
    let leaps = |at: &usize| {
        lengths[*at].is_none_or(|own| {
            let around = beside(at.checked_sub(1)).max(beside(Some(at + 1)));
            own > LEAP_IN_TOLERANCES && own > TIMES_THE_STEPS_AROUND * around
        })
    };
    let steps = 0..lengths.len();
    steps.filter(leaps).map(|at| at as u32).collect()
}

fn ends_of(outline: &[OutlineStep]) -> Vec<f64> {
    let mut ends = Vec::with_capacity(6 * outline.len());
    for step in outline {
        match step {
            OutlineStep::Move(to) | OutlineStep::Line(to) => ends.extend(to.map(f64::from)),
            OutlineStep::Cubic(points) => {
                ends.extend(points.as_flattened().iter().copied().map(f64::from));
            }
            OutlineStep::Close => {}
        }
    }
    ends
}

fn are_alike(one: &[OutlineStep], other: &[OutlineStep]) -> bool {
    let mut steps = one.iter().zip(other);
    let is_alike = |(one, other)| discriminant(one) == discriminant(other);
    one.len() == other.len() && steps.all(is_alike)
}

fn path_along(outline: &[OutlineStep]) -> CFRetained<CGPath> {
    path_of(|path| {
        let path = Some(path);
        for step in outline {
            // SAFETY: null transforms are allowed, and every outline starts with a move.
            unsafe {
                match step {
                    OutlineStep::Move(to) => {
                        let [x, y] = to.map(f64::from);
                        CGMutablePath::move_to_point(path, ptr::null(), x, y);
                    }
                    OutlineStep::Line(to) => {
                        let [x, y] = to.map(f64::from);
                        CGMutablePath::add_line_to_point(path, ptr::null(), x, y);
                    }
                    OutlineStep::Cubic(points) => {
                        let [[a, b], [c, d], [x, y]] = points.map(|point| point.map(f64::from));
                        CGMutablePath::add_curve_to_point(path, ptr::null(), a, b, c, d, x, y);
                    }
                    OutlineStep::Close => CGMutablePath::close_subpath(path),
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_leaps_where_it_has_other_steps_or_is_far_away_at_once() {
        let held = [0.0, 90.0, 0.0, 0.0, 9.0, 8.0, 9.0].map(Some);
        assert_eq!(leaps_among(&held), [1]);
        let other = [Some(3.0), None, Some(3.0), None];
        assert_eq!(leaps_among(&other), [1, 3]);
        assert!(leaps_among(&[Some(0.0), Some(7.0), Some(0.0)]).is_empty());
    }
}

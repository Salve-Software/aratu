//! What a drawing looks like, now or at each step of a track, as shapes that the compositor draws.

use std::rc::Rc;
use std::sync::Arc;

use aratu_reactive::untrack;
use aratu_scene::{
    LineCap, LineJoin, OutlineStep, Rgba, ShapeKind, ShapeStep, ShapeTrack, ShapeTracks,
};
use aratu_vector::{Affine, Cap, Item, Join, Paint, PathCommand, Point, Shape, Stroke};

use super::PanePath;
use crate::canvas::Sketch;
use crate::element::live_drawing::LiveDrawing;
use crate::element::media::ImageSource;

const MOST_SHAPES: usize = 24;
// Of all outlines over all steps. More of them take longer to hand over than a frame has.
const MOST_OUTLINE_STEPS: usize = 20_000;
const MOST_OUTLINE_STEPS_IN_A_FRAME: usize = 2_000;
const UNEVEN: f32 = 1e-3;

pub(super) fn record_step(recorders: &mut [Recorder]) -> bool {
    !LiveDrawing::are_any() || untrack(|| recorders.iter_mut().all(Recorder::record))
}

pub(super) fn put_on(paths: &mut [PanePath], recorders: Vec<Recorder>) -> Vec<usize> {
    if !LiveDrawing::are_any() {
        return Vec::new();
    }
    let nodes = recorders.into_iter().map(|recorder| {
        untrack(|| recorder.have_the_shown_one_asked_for_last());
        let mut paths = paths.iter_mut();
        if let Some(path) = paths.find(|path| path.pane == recorder.pane) {
            path.shapes = Some(recorder.tracks);
        }
        recorder.node
    });
    nodes.collect()
}

struct Look {
    kind: ShapeKind,
    step: ShapeStep,
}

pub(crate) fn plain_shapes_in(sketch: &Sketch) -> Option<ShapeTracks> {
    let looks = looks_of(sketch)?;
    let is_little = outline_steps_in(&looks) <= MOST_OUTLINE_STEPS_IN_A_FRAME;
    let shapes = looks.into_iter().map(|Look { kind, step }| ShapeTrack {
        kind,
        steps: vec![step],
    });
    let room = sketch.drawing.size;
    is_little.then(|| ShapeTracks {
        room,
        shapes: shapes.collect(),
    })
}

fn outline_steps_in(looks: &[Look]) -> usize {
    looks.iter().map(|look| look.step.outline.len()).sum()
}

pub(super) struct Recorder {
    pub(super) node: usize,
    pub(super) pane: usize,
    tracks: ShapeTracks,
    drawing: Rc<LiveDrawing>,
    steps: usize,
    outline_steps_left: usize,
}

impl Recorder {
    pub(super) fn of_plain_shapes(
        (node, pane): (usize, usize),
        drawing: Rc<LiveDrawing>,
        steps: usize,
    ) -> Option<Self> {
        if drawing.is_for_frames.get() {
            return None;
        }
        let is_little = |looks: &[Look]| outline_steps_in(looks) * steps <= MOST_OUTLINE_STEPS;
        let now = looks_now(&drawing).filter(|(_, looks)| is_little(looks));
        drawing.is_for_frames.set(now.is_none());
        let shapes = Vec::new();
        now.map(|(room, _)| Self {
            node,
            pane,
            tracks: ShapeTracks { room, shapes },
            drawing,
            steps: 0,
            outline_steps_left: 2 * MOST_OUTLINE_STEPS,
        })
    }

    fn record(&mut self) -> bool {
        let is_recorded = self.add_step().is_some();
        self.drawing.is_for_frames.set(!is_recorded);
        is_recorded
    }

    fn have_the_shown_one_asked_for_last(&self) {
        (self.drawing.source)();
    }

    fn add_step(&mut self) -> Option<()> {
        let is_as_before = self.steps > 0 && (self.drawing.is_alike)();
        if !is_as_before {
            self.look_again()?;
        }
        self.steps += 1;
        for shape in &mut self.tracks.shapes {
            if shape.steps.len() < self.steps
                && let Some(last) = shape.steps.last().cloned()
            {
                (shape.steps).push(if is_as_before { last } else { unseen(last) });
            }
        }
        Some(())
    }

    fn look_again(&mut self) -> Option<()> {
        let ShapeTracks { room, shapes } = &mut self.tracks;
        let (_, looks) = looks_now(&self.drawing).filter(|(now, _)| now == room)?;
        let mut at = 0;
        for Look { kind, step } in looks {
            self.outline_steps_left = self.outline_steps_left.checked_sub(step.outline.len())?;
            let same_kind = shapes[at..].iter().position(|shape| shape.kind == kind);
            if let Some(left_out_now) = same_kind {
                at += left_out_now;
            } else {
                let steps = vec![unseen(step.clone()); self.steps];
                shapes.insert(at, ShapeTrack { kind, steps });
            }
            let steps = &mut shapes[at].steps;
            let as_before = steps.last().filter(|last| **last == step).cloned();
            steps.push(as_before.unwrap_or(step));
            at += 1;
        }
        (shapes.len() <= MOST_SHAPES).then_some(())
    }
}

fn unseen(step: ShapeStep) -> ShapeStep {
    let outline = Arc::default();
    ShapeStep { outline, ..step }
}

fn looks_now(of: &LiveDrawing) -> Option<([f32; 2], Vec<Look>)> {
    let ImageSource::Drawing(sketch) = (of.source)() else {
        return None;
    };
    Some((sketch.drawing.size, looks_of(&sketch)?))
}

fn looks_of(Sketch { drawing, .. }: &Sketch) -> Option<Vec<Look>> {
    let mut looks = Vec::new();
    add_looks(&drawing.items, 1.0, &mut looks)?;
    let are_few = looks.len() <= MOST_SHAPES && drawing.origin == [0.0; 2];
    are_few.then_some(looks)
}

fn add_looks(items: &[Item], opacity: f32, looks: &mut Vec<Look>) -> Option<()> {
    for item in items {
        match item {
            Item::Shape(shape) if shape.steps.iter().all(is_no_line) => {}
            Item::Shape(shape) => looks.push(look_of(shape, opacity)?),
            Item::Group(group) => {
                let is_cut = group.area.is_some() || !group.stencils.is_empty();
                let opacity = opacity * group.opacity;
                let fades_together = opacity < 1.0 && group.items.len() > 1;
                if is_cut || group.filter.is_some() || fades_together {
                    return None;
                }
                add_looks(&group.items, opacity, looks)?;
            }
            Item::Bitmap(_) => return None,
        }
    }
    Some(())
}

fn is_no_line(step: &PathCommand) -> bool {
    matches!(step, PathCommand::Move(_) | PathCommand::Close)
}

fn look_of(shape: &Shape, opacity: f32) -> Option<Look> {
    let [red, green, blue] = match shape.paint {
        Paint::Color(color) => color,
        Paint::Ink => [0; 3],
        Paint::Gradient(_) => return None,
    };
    let alpha = (shape.opacity * opacity).clamp(0.0, 1.0) * 255.0 + 0.5;
    let (kind, width, dash_offset) = match &shape.stroke {
        None => {
            let is_even_odd = shape.even_odd;
            (ShapeKind::Fill { is_even_odd }, 0.0, 0.0)
        }
        Some(stroke) => {
            let by = even_scale(&shape.map)?;
            let (width, dash_offset) = (stroke.width * by, stroke.dash_offset * by);
            (width.is_finite() && dash_offset.is_finite()).then_some(())?;
            (line_of(stroke, by), width, dash_offset)
        }
    };
    Some(Look {
        kind,
        step: ShapeStep {
            outline: outline_of(&shape.steps, &shape.map)?.into(),
            color: Rgba([red, green, blue, alpha as u8]),
            width,
            dash_offset,
        },
    })
}

// A line that is wider in one direction than in another is no line for the compositor.
fn even_scale(map: &Affine) -> Option<f32> {
    let [a, b, c, d, ..] = map.0;
    let (across, down) = (a.hypot(b), c.hypot(d));
    let is_even = (across - down).abs() <= across * UNEVEN;
    let is_square = (a * c + b * d).abs() <= across * down * UNEVEN;
    (is_even && is_square).then_some(across)
}

fn line_of(stroke: &Stroke, by: f32) -> ShapeKind {
    ShapeKind::Line {
        cap: match stroke.cap {
            Cap::Butt => LineCap::Butt,
            Cap::Round => LineCap::Round,
            Cap::Square => LineCap::Square,
        },
        join: match stroke.join {
            Join::Miter => LineJoin::Miter,
            Join::Round => LineJoin::Round,
            Join::Bevel => LineJoin::Bevel,
        },
        miter: stroke.miter,
        dashes: stroke.dashes.iter().map(|dash| dash * by).collect(),
    }
}

fn outline_of(steps: &[PathCommand], map: &Affine) -> Option<Vec<OutlineStep>> {
    let mut now: Point = [0.0; 2];
    let mut start = now;
    let steps = steps.iter().map(|step| {
        let step = step.through(map);
        let (to, step) = match step {
            PathCommand::Move(to) => {
                start = to;
                (to, OutlineStep::Move(to))
            }
            PathCommand::Line(to) => (to, OutlineStep::Line(to)),
            PathCommand::Quad([control, to]) => {
                let toward = |end: Point| {
                    [0, 1].map(|side| end[side] + (control[side] - end[side]) * 2.0 / 3.0)
                };
                (to, OutlineStep::Cubic([toward(now), toward(to), to]))
            }
            PathCommand::Cubic(points) => (points[2], OutlineStep::Cubic(points)),
            PathCommand::Close => (start, OutlineStep::Close),
        };
        now = to;
        step
    });
    let steps: Vec<_> = steps.collect();
    let begins = matches!(steps.first(), Some(OutlineStep::Move(_)));
    (begins && steps.iter().all(is_finite)).then_some(steps)
}

fn is_finite(step: &OutlineStep) -> bool {
    let ends = match step {
        OutlineStep::Move(to) | OutlineStep::Line(to) => std::slice::from_ref(to),
        OutlineStep::Cubic(points) => points,
        OutlineStep::Close => &[],
    };
    ends.as_flattened().iter().all(|side| side.is_finite())
}

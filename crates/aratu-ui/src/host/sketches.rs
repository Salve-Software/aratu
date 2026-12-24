//! What apps draw on canvases: pictures painted when they are placed, as large as they are shown.

use std::time::{Duration, Instant};

use aratu_scene::{Corners, Image, ImageId, Rect, Scene};
use aratu_vector::Painted;

use super::{Host, with};
use crate::canvas::Sketch;
use crate::clock;

const LONGEST: f32 = 4_096.0;
const KEPT_FOR: Duration = Duration::from_secs(1);

pub(super) fn scale_in(frame: Rect, scale: f32) -> f32 {
    scale.min(LONGEST / frame.w.max(frame.h))
}

pub(super) fn part_of(frame: Rect, part: Rect) -> Rect {
    part.at(frame.x + part.x, frame.y + part.y)
}

pub(super) fn corners_in(frame: Rect, part: Rect, corners: Corners) -> Corners {
    let (left, top) = (part.x <= 0.0, part.y <= 0.0);
    let right = part.x + part.w >= frame.w;
    let bottom = part.y + part.h >= frame.h;
    let touched = [
        (Corners::TOP_LEFT, top && left),
        (Corners::TOP_RIGHT, top && right),
        (Corners::BOTTOM_LEFT, bottom && left),
        (Corners::BOTTOM_RIGHT, bottom && right),
    ];
    let kept = touched.into_iter();
    let kept = kept.filter(|(corner, is_touched)| *is_touched && corners.contains(*corner));
    kept.fold(Corners::NONE, |kept, (corner, _)| kept | corner)
}

pub(super) struct LastSketch {
    node: usize,
    sketch: Sketch,
    painted: Painted,
    until: Instant,
}

impl Host {
    pub(super) fn paint_sketch(
        &mut self,
        scene: &mut Scene,
        node: usize,
        sketch: &Sketch,
        scale: f32,
    ) -> Option<(ImageId, Rect)> {
        let was_shown = self.pictures.was_shown(node);
        let pictures = &mut self.pictures;
        let rasterizer = &mut pictures.rasterizer;
        let last = pictures.last_sketch.take();
        let last = last.filter(|last| last.node == node && last.painted.scale() == scale);
        let painted = match last {
            Some(LastSketch {
                sketch: before,
                painted,
                ..
            }) => painted.update(&before.drawing, &sketch.drawing, rasterizer)?,
            None => Painted::new(&sketch.drawing, scale, rasterizer)?,
        };
        let [x, y] = painted.corner().map(|side| side as f32 / scale);
        let [width, height] = painted.size();
        let part = Rect::new(x, y, width as f32 / scale, height as f32 / scale);
        let image = if pictures.waker.is_some() {
            aratu_shell::share_pixels(width, height, painted.bytes())
        } else {
            Image::new(width, height, painted.bytes())
        };
        if was_shown {
            pictures.last_sketch = Some(LastSketch {
                node,
                sketch: sketch.clone(),
                painted,
                until: clock::now() + KEPT_FOR,
            });
        }
        Some((scene.images.insert(image?), part))
    }

    pub(super) fn forget_last_sketch(&mut self, now: Instant) {
        self.pictures.last_sketch.take_if(|last| last.until <= now);
    }
}

pub(crate) fn next_release() -> Option<Instant> {
    with(|host| Some(host.pictures.last_sketch.as_ref()?.until))
}

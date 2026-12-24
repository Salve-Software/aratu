//! What apps draw on canvases: pictures painted when they are placed, as large as they are shown.

use aratu_scene::{Corners, Image, ImageId, Rect, Scene};

use super::Host;
use crate::canvas::Sketch;

const LONGEST: f32 = 4_096.0;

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

impl Host {
    pub(super) fn paint_sketch(
        &self,
        scene: &mut Scene,
        sketch: &Sketch,
        scale: f32,
    ) -> Option<(ImageId, Rect)> {
        let painted = sketch.drawing.paint_covered(scale)?;
        let [x, y] = painted.corner.map(|side| side as f32 / scale);
        let [width, height] = painted.size;
        let part = Rect::new(x, y, width as f32 / scale, height as f32 / scale);
        let image = Image::new(width, height, painted.texels)?;
        let image = self.pictures.place()(image);
        Some((scene.images.insert(image), part))
    }
}

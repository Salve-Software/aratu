//! What apps draw on canvases: pictures painted when they are placed, as large as they are shown.

use std::time::{Duration, Instant};

use aratu_scene::{Corners, Image, ImageId, Rect, Scene, TexelRegion};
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
    image: ImageId,
    painted: Painted,
    until: Instant,
}

impl LastSketch {
    fn new(node: usize, sketch: &Sketch, image: ImageId, painted: Painted) -> Self {
        Self {
            node,
            sketch: sketch.clone(),
            image,
            painted,
            until: clock::now() + KEPT_FOR,
        }
    }
}

fn place_of(painted: &Painted) -> Rect {
    let [x, y] = painted.corner().map(|side| side as f32 / painted.scale());
    let [width, height] = painted.size().map(|side| side as f32 / painted.scale());
    Rect::new(x, y, width, height)
}

fn is_updated(scene: &mut Scene, image: ImageId, painted: &Painted) -> bool {
    let Some(changed) = painted.changed() else {
        return true;
    };
    let [[x, y], [width, height]] = changed;
    let region = TexelRegion {
        x,
        y,
        width,
        height,
    };
    (scene.images).update(image, region, painted.rows(changed))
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
        let rasterizer = &mut self.pictures.rasterizer;
        let painted = Painted::new(&sketch.drawing, scale, rasterizer)?;
        let image = self.image_of(&painted)?;
        let (image, part) = (scene.images.insert(image), place_of(&painted));
        if was_shown {
            self.forget_last_sketch(scene, |_| true);
            let last = LastSketch::new(node, sketch, image, painted);
            self.pictures.last_sketch = Some(last);
        }
        Some((image, part))
    }

    // Changes the image of a canvas where its drawing changed, and returns it with its place.
    pub(super) fn repaint_sketch(
        &mut self,
        scene: &mut Scene,
        node: usize,
        (image, part): (ImageId, Rect),
        sketch: &Sketch,
        scale: f32,
    ) -> Option<(ImageId, Rect)> {
        self.forget_last_sketch(scene, |last| {
            last.node != node || last.painted.scale() != scale
        });
        let last = self.pictures.last_sketch.take()?;
        let (before, now) = (&last.sketch.drawing, &sketch.drawing);
        let rasterizer = &mut self.pictures.rasterizer;
        let painted = last.painted.update(before, now, rasterizer)?;
        let place = place_of(&painted);
        let image = if place == part && is_updated(scene, image, &painted) {
            image
        } else {
            let other = self.image_of(&painted)?;
            scene.images.remove(image);
            scene.images.insert(other)
        };
        self.pictures.last_sketch = Some(LastSketch::new(node, sketch, image, painted));
        Some((image, place))
    }

    fn image_of(&self, painted: &Painted) -> Option<Image> {
        let ([width, height], pixels) = (painted.size(), painted.bytes());
        if self.pictures.waker.is_some() {
            aratu_shell::share_pixels(width, height, pixels)
        } else {
            Image::new(width, height, pixels)
        }
    }

    pub(super) fn forget_old_sketch(&mut self, scene: &Scene) {
        let now = clock::now();
        self.forget_last_sketch(scene, |last| last.until <= now);
    }

    pub(super) fn forget_last_sketch(
        &mut self,
        scene: &Scene,
        is_forgotten: impl FnOnce(&mut LastSketch) -> bool,
    ) {
        if let Some(last) = self.pictures.last_sketch.take_if(is_forgotten) {
            scene.images.settle(last.image);
        }
    }
}

pub(crate) fn next_release() -> Option<Instant> {
    with(|host| Some(host.pictures.last_sketch.as_ref()?.until))
}

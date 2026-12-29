//! What apps draw on canvases: pictures painted when they are placed, as large as they are shown.

use std::time::{Duration, Instant};

use aratu_scene::{Image, ImageId, Radii, Rect, Scene, TexelRegion};
use aratu_vector::Painted;
use smallvec::SmallVec;

use super::{Host, with};
use crate::canvas::Sketch;
use crate::clock;

const LONGEST: f32 = 4_096.0;
const KEPT_FOR: Duration = Duration::from_secs(1);
const BYTES_OF_A_PHONE_SCREEN: usize = 16 << 20;

pub(crate) fn scale_in([width, height]: [f32; 2], scale: f32) -> f32 {
    scale.min(LONGEST / width.max(height))
}

pub(super) fn part_of(frame: Rect, part: Rect) -> Rect {
    part.at(frame.x + part.x, frame.y + part.y)
}

pub(super) fn radii_in(frame: Rect, part: Rect, radii: Radii) -> Radii {
    let (left, top) = (part.x <= 0.0, part.y <= 0.0);
    let right = part.x + part.w >= frame.w;
    let bottom = part.y + part.h >= frame.h;
    let touched = [top && left, top && right, bottom && left, bottom && right];
    let radii = radii.to_array();
    Radii::each(std::array::from_fn(|corner| {
        if touched[corner] { radii[corner] } else { 0.0 }
    }))
}

pub(super) struct LastSketch {
    sketch: Sketch,
    image: ImageId,
    painted: Painted,
    until: Instant,
}

impl LastSketch {
    fn new(sketch: &Sketch, image: ImageId, painted: Painted) -> Self {
        Self {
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
    let regions = painted.changed();
    let regions = regions.map(|[[x, y], [width, height]]| TexelRegion {
        x,
        y,
        width,
        height,
    });
    let regions: SmallVec<[TexelRegion; 4]> = regions.collect();
    let rows = painted.changed().flat_map(|part| painted.rows(part));
    (scene.images).update_parts(image, &regions, rows)
}

// Has the canvases drawn again whose texts were made for another scale than they are painted at.
pub(super) fn tell_densities() {
    let densities = with(|host| std::mem::take(&mut host.pictures.densities));
    for (asked, density) in &densities {
        asked.set(*density);
    }
}

impl Host {
    fn ask_for_letters_at(&mut self, sketch: &Sketch, scale: f32) {
        if let Some(density) = sketch.density.filter(|density| density.made_for != scale) {
            self.pictures.densities.push((density.asked, scale));
        }
    }

    pub(super) fn paint_sketch(
        &mut self,
        scene: &mut Scene,
        node: usize,
        sketch: &Sketch,
        scale: f32,
    ) -> Option<(ImageId, Rect)> {
        self.ask_for_letters_at(sketch, scale);
        let was_shown = self.pictures.was_shown(node);
        let rasterizer = &mut self.pictures.rasterizer;
        let painted = (sketch.painter.paint)(&sketch.drawing, scale, rasterizer)?;
        let image = self.image_of(&painted)?;
        let (image, part) = (scene.images.insert(image), place_of(&painted));
        if was_shown {
            self.keep_sketch(scene, LastSketch::new(sketch, image, painted));
        }
        Some((image, part))
    }

    // Changes the image of a canvas where its drawing changed, and returns it with its place.
    pub(super) fn repaint_sketch(
        &mut self,
        scene: &mut Scene,
        (image, part): (ImageId, Rect),
        sketch: &Sketch,
    ) -> Option<(ImageId, Rect)> {
        let lasts = &mut self.pictures.last_sketches;
        let last = lasts.remove(lasts.iter().position(|last| last.image == image)?);
        self.ask_for_letters_at(sketch, last.painted.scale());
        let (before, now) = (&last.sketch.drawing, &sketch.drawing);
        let rasterizer = &mut self.pictures.rasterizer;
        let painted = (sketch.painter.repaint)(last.painted, before, now, rasterizer)?;
        let place = place_of(&painted);
        let image = if place == part && is_updated(scene, image, &painted) {
            image
        } else {
            let other = self.image_of(&painted)?;
            scene.images.remove(image);
            scene.images.insert(other)
        };
        self.keep_sketch(scene, LastSketch::new(sketch, image, painted));
        Some((image, place))
    }

    fn keep_sketch(&mut self, scene: &Scene, sketch: LastSketch) {
        let lasts = &mut self.pictures.last_sketches;
        lasts.push(sketch);
        let bytes_of = |last: &LastSketch| last.painted.bytes().len();
        let mut bytes: usize = lasts.iter().map(bytes_of).sum();
        while bytes > BYTES_OF_A_PHONE_SCREEN && lasts.len() > 1 {
            let oldest = lasts.remove(0);
            bytes -= bytes_of(&oldest);
            scene.images.settle(oldest.image);
        }
    }

    fn image_of(&self, painted: &Painted) -> Option<Image> {
        let ([width, height], pixels) = (painted.size(), painted.bytes());
        if self.waker.is_some() {
            aratu_shell::share_pixels(width, height, pixels)
        } else {
            Image::new(width, height, pixels)
        }
    }

    pub(super) fn next_release(&self) -> Option<Instant> {
        Some(self.pictures.last_sketches.first()?.until)
    }

    pub(super) fn forget_old_sketches(&mut self, scene: &Scene) {
        if !self.pictures.last_sketches.is_empty() {
            let now = clock::now();
            self.forget_sketches(scene, |last| last.until <= now);
        }
    }

    pub(super) fn forget_sketches(
        &mut self,
        scene: &Scene,
        is_forgotten: impl Fn(&LastSketch) -> bool,
    ) {
        self.pictures.last_sketches.retain(|last| {
            let is_kept = !is_forgotten(last);
            if !is_kept {
                scene.images.settle(last.image);
            }
            is_kept
        });
    }
}

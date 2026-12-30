//! Paints sprites into pixels, for the size at which they show.

use aratu_ui::{Image, Rgba};
use aratu_vector::bounds::{Bounds, wider};
use aratu_vector::{Affine, Drawing, Item, Paint, PathCommand, Point, Shape};

use crate::paint::Painter;
use crate::parts::Parts;
use crate::sprite::Sprite;
use crate::stage::{Moment, ROOT, Stage};

const CLEAR_EDGE_FOR_SMOOTH_MOTION: f32 = 1.0;
const LONGEST: f32 = 4_096.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub(crate) points_of_a_unit: Point,
    pub(crate) density: f32,
    pub(crate) colors: Vec<Rgba>,
}

// `size` is in points, and `map` leads from them to the coordinate space of the sprite. A sprite that changes
// has no image.
#[derive(Debug)]
pub(crate) struct Picture {
    pub(crate) image: Option<Image>,
    pub(crate) size: Point,
    pub(crate) map: Affine,
}

#[derive(Debug)]
pub(crate) struct Pictures {
    pub(crate) look: Look,
    pub(crate) shown: Shown,
}

#[derive(Debug)]
pub(crate) enum Shown {
    Sprites(Vec<Picture>),
    Moment(f32, Option<Picture>),
}

impl Pictures {
    pub(crate) fn are(&self, look: &Look, time: Option<f32>) -> bool {
        let shown_at = match self.shown {
            Shown::Sprites(_) => None,
            Shown::Moment(time, _) => Some(time),
        };
        self.look == *look && shown_at == time
    }
}

fn diagonal([across, down]: Point) -> Affine {
    Affine([across, 0.0, 0.0, down, 0.0, 0.0])
}

struct Grid {
    texels: Point,
    corner: Point,
    size: [u32; 2],
}

impl Grid {
    fn new(texels: Point, [low, high]: Bounds, margin: f32) -> Self {
        let longest = [0, 1].map(|side| (high[side] - low[side]) * texels[side]);
        let room = LONGEST - 2.0 * margin - 2.0;
        let less = (room / longest[0].max(longest[1]).max(1.0)).min(1.0);
        Self::around(texels.map(|side| side * less), [low, high], margin)
    }

    fn around(texels: Point, [low, high]: Bounds, margin: f32) -> Self {
        let corner = [0, 1].map(|side| (low[side] * texels[side]).floor() - margin);
        let end = [0, 1].map(|side| (high[side] * texels[side]).ceil() + margin);
        Self {
            texels,
            corner,
            size: [0, 1].map(|side| (end[side] - corner[side]).max(1.0) as u32),
        }
    }

    fn map(&self) -> Affine {
        Affine::translate(self.corner.map(|side| -side)).after(&diagonal(self.texels))
    }

    fn picture(&self, image: Option<Image>, density: f32) -> Picture {
        let back = self.map().inverse().unwrap_or_default();
        Picture {
            image,
            size: self.size.map(|side| side as f32 / density),
            map: back.after(&Affine::scale(density)),
        }
    }
}

fn image_of(drawing: &Drawing, place: fn(Image) -> Image) -> Option<Image> {
    let [width, height] = drawing.size.map(|side| side as u32);
    let texels = drawing.paint([width, height]);
    Image::new(width, height, texels).map(place)
}

// Paints nothing, but keeps the pixels of a drawing that changes at their largest size.
fn reach([low, high]: Bounds) -> Item {
    Item::Shape(Shape {
        steps: vec![PathCommand::Move(low), PathCommand::Move(high)],
        map: Affine::default(),
        stroke: None,
        even_odd: false,
        paint: Paint::Ink,
        opacity: 1.0,
    })
}

impl Look {
    fn texels(&self) -> Point {
        self.points_of_a_unit.map(|side| side * self.density)
    }

    fn grid_of(&self, sprite: &Sprite) -> Grid {
        let texels = self.texels();
        if sprite.space == ROOT {
            return Grid::new(texels, sprite.bounds, 0.0);
        }
        let most = sprite.scale * texels[0].max(texels[1]);
        let grid = Grid::new([most; 2], sprite.bounds, CLEAR_EDGE_FOR_SMOOTH_MOTION);
        if sprite.is_still {
            grid
        } else {
            Grid::around(grid.texels, sprite.room, 0.0)
        }
    }

    pub(crate) fn drawing_of(
        &self,
        (stage, moment): (&Stage, &Moment),
        sprite: &Sprite,
        picture: &Picture,
    ) -> Option<Drawing> {
        let is_at_root = sprite.space == ROOT;
        let (map, size) = if is_at_root {
            let whole = [0, 1].map(|side| stage.movie.size[side] * self.points_of_a_unit[side]);
            (diagonal(self.points_of_a_unit), whole)
        } else {
            (picture.map.inverse()?, picture.size)
        };
        let painter = Painter::new(stage, moment, &self.colors);
        let mut painter = painter.at_density(self.density);
        let mut items = painter.sprite(sprite, map);
        let edge = CLEAR_EDGE_FOR_SMOOTH_MOTION / self.density;
        let reached = sprite.bounds.map(|corner| map.apply(corner));
        items.push(reach(wider(reached, [edge; 2])));
        Some(painter.finish(items, size))
    }

    pub(crate) fn paint_sprites(self, parts: &Parts, place: fn(Image) -> Image) -> Pictures {
        let stage = &parts.stage;
        let moment = stage.at(stage.passes[0]);
        let mut painted: Vec<(Drawing, Option<Image>)> = Vec::new();
        let pictures = parts.sprites.iter().map(|sprite| {
            let grid = self.grid_of(sprite);
            if !sprite.is_still {
                return grid.picture(None, self.density);
            }
            let mut painter = Painter::new(stage, &moment, &self.colors);
            let items = painter.sprite(sprite, grid.map());
            let drawing = painter.finish(items, grid.size.map(|side| side as f32));
            let known = painted.iter().find(|(known, _)| *known == drawing);
            let image = if let Some((_, image)) = known {
                image.clone()
            } else {
                let image = image_of(&drawing, place);
                painted.push((drawing, image.clone()));
                image
            };
            grid.picture(image, self.density)
        });
        let shown = Shown::Sprites(pictures.collect());
        Pictures { look: self, shown }
    }

    pub(crate) fn paint_moment(
        self,
        parts: &Parts,
        time: f32,
        place: fn(Image) -> Image,
    ) -> Pictures {
        let [first, last] = parts.stage.passes;
        let (stage, moment) = (&parts.stage, parts.stage.at(time.clamp(first, last)));
        let mut painter = Painter::new(stage, &moment, &self.colors);
        let bounds = painter.bounds_of_all(&parts.sprites);
        let picture = bounds.map(|bounds| {
            let grid = Grid::new(self.texels(), bounds, 0.0);
            let mut painter = Painter::new(stage, &moment, &self.colors);
            let items = painter.all(&parts.sprites, grid.map());
            let drawing = painter.finish(items, grid.size.map(|side| side as f32));
            grid.picture(image_of(&drawing, place), self.density)
        });
        let shown = Shown::Moment(time, picture);
        Pictures { look: self, shown }
    }

    pub(crate) fn pixels_to_paint(&self, parts: &Parts, is_moment: bool) -> f32 {
        let [across, down] = self.texels();
        let whole = parts.stage.movie.size;
        if is_moment {
            return whole[0] * across * whole[1] * down;
        }
        let still = parts.sprites.iter().filter(|sprite| sprite.is_still);
        let areas = still.map(|sprite| {
            let [width, height] = self.grid_of(sprite).size;
            width as f32 * height as f32
        });
        areas.sum()
    }
}

//! The elements of a movie: an image for each sprite, which is moved, and a drawing for each that changes.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use aratu_ui::{
    Element, Fit, Image, ImageSource, Length, Rgba, Side, Signal, Sketch, made_image, row,
};
use aratu_vector::bounds::Bounds;
use aratu_vector::{Affine, Point};

use crate::parts::{Parts, Run};
use crate::pictures::{Look, Picture, Pictures, Shown};
use crate::sprite::Sprite;
use crate::stage::{Moment, ROOT};

pub(crate) enum Clock {
    Own(Signal<f32>),
    Followed(Box<dyn Fn() -> f32>),
}

pub(crate) struct Player {
    pub(crate) parts: Arc<Parts>,
    pub(crate) clock: Clock,
    pub(crate) size: Signal<Point>,
    pub(crate) fit: Fit,
    pub(crate) colors: Vec<Box<dyn Fn() -> Rgba>>,
    now: RefCell<Now>,
}

#[derive(Default)]
struct Now {
    time: f32,
    moment: Option<Moment>,
}

struct Drawn {
    run: Run,
    points: Point,
    colors: Vec<Rgba>,
    sketch: Sketch,
}

fn still(pixels: &Image) -> Element {
    made_image(ImageSource::Pixels(pixels.clone())).fit(Fit::Fill)
}

fn at_fractions(element: Element, [low, high]: Bounds, whole: Point) -> Element {
    let part = |side: usize, length: f32| Length::Fraction(length / whole[side]);
    element
        .absolute()
        .length(Side::Left, part(0, low[0]))
        .length(Side::Top, part(1, low[1]))
        .length(Side::Width, part(0, high[0] - low[0]))
        .length(Side::Height, part(1, high[1] - low[1]))
}

impl Player {
    pub(crate) fn new(
        parts: Arc<Parts>,
        clock: Clock,
        (size, fit): (Signal<Point>, Fit),
        colors: Vec<Box<dyn Fn() -> Rgba>>,
    ) -> Self {
        Self {
            parts,
            clock,
            size,
            fit,
            colors,
            now: RefCell::default(),
        }
    }

    pub(crate) fn time(&self) -> f32 {
        let [first, last] = self.parts.stage.passes;
        let time = match &self.clock {
            Clock::Own(time) => time.get(),
            Clock::Followed(part) => {
                let part = part();
                let part = if part.is_nan() { 0.0 } else { part };
                first + (last - first) * part.clamp(0.0, 1.0)
            }
        };
        time.clamp(first, last)
    }

    pub(crate) fn colors(&self) -> Vec<Rgba> {
        self.colors.iter().map(|color| color()).collect()
    }

    // The points for each unit of the movie, or `None` before the element has a size.
    pub(crate) fn points(&self) -> Option<Point> {
        let (room, own) = (self.size.get(), self.parts.stage.movie.size);
        let by = [room[0] / own[0], room[1] / own[1]];
        let by = match self.fit {
            Fit::Contain => [by[0].min(by[1]); 2],
            Fit::Cover => [by[0].max(by[1]); 2],
            Fit::Fill => by,
            Fit::Center => [1.0; 2],
        };
        let has_room = room[0] > 0.0 && room[1] > 0.0;
        has_room.then_some(by)
    }

    fn whole(&self) -> Point {
        let (own, by) = (self.parts.stage.movie.size, self.points());
        let by = by.unwrap_or_default();
        [own[0] * by[0], own[1] * by[1]]
    }

    fn at_moment<R>(&self, time: f32, read: impl FnOnce(&Moment) -> R) -> R {
        let mut now = self.now.borrow_mut();
        let is_there = now.time == time && now.moment.is_some();
        let moment = now.moment.get_or_insert_default();
        if !is_there {
            self.parts.stage.go_to(time, moment);
        }
        let read = read(moment);
        now.time = time;
        read
    }

    fn map_of(&self, sprite: usize, own: &Affine) -> [f32; 6] {
        let space = self.parts.sprites[sprite].space;
        let map = self.at_moment(self.time(), |moment| {
            self.parts.stage.map(moment, space, ROOT)
        });
        let [across, down] = self.points().unwrap_or_default();
        let points = Affine([across, 0.0, 0.0, down, 0.0, 0.0]);
        points.after(&map).after(own).0
    }

    fn opacity_of(&self, sprite: usize) -> f32 {
        let veil = self.parts.sprites[sprite].veil.as_ref();
        self.at_moment(self.time(), |moment| self.parts.stage.opacity(moment, veil))
    }

    pub(crate) fn show(self: &Rc<Self>, pictures: &Arc<Pictures>) -> Element {
        let whole = self.view(pictures.look.points_of_a_unit);
        match &pictures.shown {
            Shown::Moment(_, None) => whole,
            Shown::Moment(_, Some(picture)) => {
                whole.child(self.standing(picture, pictures.look.points_of_a_unit))
            }
            Shown::Sprites(all) => {
                let is_free = |sprite: &Sprite| sprite.space != ROOT && sprite.clip.is_none();
                let may_leave = self.parts.sprites.iter().any(is_free);
                let whole = if may_leave { whole.clip() } else { whole };
                let sprites = self.parts.sprites.iter().zip(all).enumerate();
                let sprites = sprites
                    .map(|(at, (sprite, picture))| self.sprite(at, (sprite, picture), pictures));
                whole.children(sprites)
            }
        }
    }

    // The box of the movie in the element, which may have another aspect ratio.
    fn view(self: &Rc<Self>, points: Point) -> Element {
        let own = self.parts.stage.movie.size;
        let room = self.size.get_untracked();
        let is_whole = [0, 1].map(|side| (own[side] * points[side] - room[side]).abs() < 0.5);
        let view = row().absolute();
        if is_whole == [true; 2] {
            view.left(0.0).top(0.0).fill()
        } else {
            let place = |side: usize| {
                let player = Rc::clone(self);
                move || (player.size.get()[side] - player.whole()[side]) / 2.0
            };
            let length = |side: usize| {
                let player = Rc::clone(self);
                move || player.whole()[side]
            };
            let view = view.left(place(0)).top(place(1));
            view.width(length(0)).height(length(1))
        }
    }

    fn standing(&self, picture: &Picture, points: Point) -> Element {
        let shown = self.parts.stage.movie.size;
        let corner = picture.map.apply([0.0; 2]);
        let end = picture.map.apply(picture.size);
        let shown = [shown[0] * points[0], shown[1] * points[1]];
        let place = [corner, end].map(|at| [at[0] * points[0], at[1] * points[1]]);
        match &picture.image {
            Some(pixels) => at_fractions(still(pixels), place, shown),
            None => row().absolute(),
        }
    }

    fn sprite(
        self: &Rc<Self>,
        at: usize,
        (sprite, picture): (&Sprite, &Picture),
        pictures: &Arc<Pictures>,
    ) -> Element {
        let shown = if sprite.is_still && sprite.space == ROOT {
            self.standing(picture, pictures.look.points_of_a_unit)
        } else {
            let shown = match &picture.image {
                Some(pixels) => still(pixels),
                None if sprite.is_still => row(),
                None => self.drawing(at, pictures),
            };
            let shown = shown.absolute().left(0.0).top(0.0);
            if sprite.space == ROOT {
                shown.fill().mapped(Affine::default().0)
            } else {
                let (player, own) = (Rc::clone(self), picture.map);
                let [width, height] = picture.size;
                shown
                    .size(width, height)
                    .mapped(move || player.map_of(at, &own))
            }
        };
        let shown = match (&sprite.veil, sprite.space) {
            (None, _) => shown,
            (Some(_), ROOT) => self.veiled(shown.mapped(Affine::default().0), at),
            (Some(_), _) => self.veiled(shown, at),
        };
        match sprite.clip {
            Some(clip) => self.clipped(shown, clip),
            None => shown,
        }
    }

    fn veiled(self: &Rc<Self>, shown: Element, at: usize) -> Element {
        let player = Rc::clone(self);
        shown.opacity(move || player.opacity_of(at))
    }

    fn clipped(&self, shown: Element, [low, high]: Bounds) -> Element {
        let whole = self.parts.stage.movie.size;
        let room = [high[0] - low[0], high[1] - low[1]].map(|side| side.max(f32::EPSILON));
        let corner = low.map(|side| -side);
        let end = [corner[0] + whole[0], corner[1] + whole[1]];
        let inside = at_fractions(row(), [corner, end], room).child(shown);
        at_fractions(row().clip(), [low, high], whole).child(inside)
    }

    fn drawing(self: &Rc<Self>, at: usize, pictures: &Arc<Pictures>) -> Element {
        let drawn = Rc::new(RefCell::new(None::<Drawn>));
        let (player, last) = (Rc::clone(self), Rc::clone(&drawn));
        let is_alike = move || {
            let run = player.parts.run_at(at, player.time());
            last.borrow()
                .as_ref()
                .is_some_and(|last| run.looks_as(last.run))
        };
        let (player, pictures) = (Rc::clone(self), Arc::clone(pictures));
        let source = move || {
            let before = drawn.take();
            let mut last = drawn.borrow_mut();
            ImageSource::Drawing(player.draw(at, &pictures, before, &mut last))
        };
        made_image(source).alike_while(is_alike)
    }

    fn draw(
        &self,
        at: usize,
        pictures: &Pictures,
        before: Option<Drawn>,
        last: &mut Option<Drawn>,
    ) -> Sketch {
        let time = self.time();
        let (run, sprite) = (self.parts.run_at(at, time), &self.parts.sprites[at]);
        let mut look = Look {
            points_of_a_unit: pictures.look.points_of_a_unit,
            density: pictures.look.density,
            colors: self.colors(),
        };
        if sprite.space == ROOT {
            look.points_of_a_unit = self.points().unwrap_or(look.points_of_a_unit);
        }
        let points = look.points_of_a_unit;
        let is_as = |before: &Drawn| {
            run.looks_as(before.run)
                && before.points == look.points_of_a_unit
                && before.colors == look.colors
        };
        if let Some(before) = before.filter(is_as) {
            return last.insert(before).sketch.clone();
        }
        let drawing = match &pictures.shown {
            Shown::Sprites(all) => self.at_moment(time, |moment| {
                look.drawing_of((&self.parts.stage, moment), sprite, &all[at])
            }),
            Shown::Moment(..) => None,
        };
        let drawing = drawing.unwrap_or_default();
        let [low, high] = sprite.bounds;
        let reach = [0, 1].map(|side| (high[side] - low[side]) * sprite.scale * points[side]);
        let drawn = Drawn {
            run,
            points: look.points_of_a_unit,
            colors: look.colors,
            sketch: Sketch::drawn(drawing, reach),
        };
        last.insert(drawn).sketch.clone()
    }
}

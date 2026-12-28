//! The tiles of a map: a sheet for each zoom, which moves as one.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{
    Element, Fit, HitTest, ImageSource, ImageState, Length, Memo, Side, Signal, column,
    display_scale, effect, image, memo, on_cleanup, preload_image, signal,
};
use rustc_hash::FxHashMap;

use crate::Tile;
use crate::camera::MapCamera;
use crate::cover::{Cover, Sheet, Sight, Spot, under, zoom_of_tiles};
use crate::look::Look;
use crate::mercator::width_at;
use crate::tiles::Tiles;
use crate::words;

const LOOK_AHEAD: f64 = 96.0;
const ZOOMS_TO_THE_GROUND: u8 = 4;
const GROUND_AHEAD: f64 = 1_500.0;
const SECONDS_OF_A_REQUEST: f64 = 0.25;

type ImageOf = Rc<dyn Fn(Tile) -> ImageSource>;

#[derive(Clone)]
struct Book {
    are_there: Rc<RefCell<FxHashMap<Spot, bool>>>,
    changes: Signal<u32>,
}

impl Book {
    fn new() -> Self {
        Self {
            are_there: Rc::default(),
            changes: signal(0),
        }
    }

    fn follow(&self) {
        self.changes.with(|_| ());
    }

    fn has(&self, spot: &Spot) -> bool {
        self.are_there.borrow().get(spot) == Some(&true)
    }

    fn note(&self, spot: Spot, is_there: bool) {
        let before = self.are_there.borrow_mut().insert(spot, is_there);
        self.tell(before == Some(true), is_there);
    }

    fn forget(&self, spot: Spot) {
        let before = self.are_there.borrow_mut().remove(&spot);
        self.tell(before == Some(true), false);
    }

    fn tell(&self, was_there: bool, is_there: bool) {
        if was_there != is_there {
            self.changes
                .update(|changes| *changes = changes.wrapping_add(1));
        }
    }
}

#[derive(Clone)]
struct Ground {
    camera: MapCamera,
    tiles: Tiles,
    book: Book,
}

impl Ground {
    fn zoom(&self, look: Look) -> u8 {
        zoom_of_tiles(look, self.tiles.side, &self.tiles.zooms)
    }

    fn sight(&self, look: Look, around: f64) -> Sight {
        Sight::new(look, self.camera.room.get(), around)
    }

    fn wanted(&self, look: Look, seen: &[Spot]) -> Vec<Spot> {
        let Some(later) = self.camera.look_in(SECONDS_OF_A_REQUEST) else {
            return seen.to_vec();
        };
        let sight = self.sight(later, LOOK_AHEAD);
        let is_near = self.zoom(later) == self.zoom(look);
        let is_wanted = |spot: &&Spot| is_near && sight.has(**spot) || self.book.has(spot);
        seen.iter().filter(is_wanted).copied().collect()
    }

    fn cover(&self) -> Cover {
        self.book.follow();
        let (look, room) = (self.camera.look.get(), self.camera.room.get());
        if room[0] <= 0.0 || room[1] <= 0.0 {
            return Cover::default();
        }
        let z = self.zoom(look);
        let seen = self.sight(look, LOOK_AHEAD).tiles(z);
        let wanted = self.wanted(look, &seen);
        let mut cover = Cover::new(z, &seen, wanted, |spot| self.book.has(spot));
        let ground = z - ZOOMS_TO_THE_GROUND.min(z - self.tiles.zooms.start());
        let under = under(&seen, z - ground);
        let around = self.sight(look, GROUND_AHEAD);
        if under.iter().any(|spot| self.book.has(spot)) {
            cover.add(around.tiles(ground));
        }
        cover.add(under);
        let is_whole = cover.is_whole;
        let stays = |(spot, is_there): (&Spot, &bool)| {
            let stands_in = !is_whole && spot.z < z && *is_there;
            let is_under = stands_in || spot.z == ground;
            (is_under && around.has(*spot)).then_some(*spot)
        };
        cover.add(self.book.are_there.borrow().iter().filter_map(stays));
        cover.sorted()
    }

    // Those that stay keep their places, and the new ones are asked for from the middle on.
    fn of_sheet(&self, z: u8, cover: Memo<Cover>) -> Memo<Vec<Spot>> {
        let (ground, mut spots) = (self.clone(), Vec::new());
        memo(move || {
            cover.with(|cover| {
                let now = cover.of_zoom(z);
                spots.retain(|spot| now.binary_search(spot).is_ok());
                let mut new = now.to_vec();
                new.retain(|spot| !spots.contains(spot));
                let look = ground.camera.look.get_untracked();
                ground
                    .sight(look, GROUND_AHEAD)
                    .sort_from_the_middle(&mut new);
                spots.append(&mut new);
            });
            spots.clone()
        })
    }

    fn load_the_end_ahead(&self) {
        let ground = self.clone();
        effect(move || {
            let Some(end) = ground.camera.end_of_way() else {
                return;
            };
            for spot in ground.sight(end, LOOK_AHEAD).tiles(ground.zoom(end)) {
                let source = (ground.tiles.image)(spot.tile());
                preload_image(source, [ground.tiles.side; 2]);
            }
        });
    }

    fn sheet(&self, sheet: Sheet, cover: Memo<Cover>) -> Element {
        let spots = self.of_sheet(sheet.z, cover);
        let is_covered = memo(move || cover.with(|cover| cover.is_whole && sheet.z < cover.z));
        let (look, side) = (self.camera.look, self.tiles.side);
        let times = move || width_at(look.get().zoom - f64::from(sheet.z)) / f64::from(side);
        let (book, image) = (self.book.clone(), Rc::clone(&self.tiles.image));
        let tile = move |spot: Spot| {
            let place = sheet.place_of(spot).map(|tiles| tiles as f32 * side);
            let tile = tile(spot, Rc::clone(&image), &book).size(side, side);
            tile.absolute().left(place[0]).top(place[1])
        };
        around_the_middle()
            .offset(move || {
                let place = look.get().on_screen(sheet.point());
                in_whole_pixels(place, times() == 1.0 && look.get().bearing == 0.0)
            })
            .scale(move || times() as f32)
            .rotation(move || -look.get().bearing as f32)
            .opacity(move || if is_covered.get() { 0.0 } else { 1.0 })
            .each_value(move || spots.get(), tile)
    }
}

pub(crate) fn tiles(tiles: &Tiles, camera: MapCamera) -> Element {
    let ground = Ground {
        camera,
        tiles: tiles.clone(),
        book: Book::new(),
    };
    ground.load_the_end_ahead();
    let of_map = ground.clone();
    let cover = memo(move || of_map.cover());
    let mut before = Vec::new();
    let sheets = memo(move || {
        let middle = camera.look.get_untracked().middle;
        let zoom_of = |spot: &Spot| spot.z;
        let mut zooms: Vec<u8> = cover.with(|cover| cover.spots.iter().map(zoom_of).collect());
        zooms.dedup();
        let sheets = zooms.into_iter().map(|z| Sheet::near(middle, z, &before));
        before = sheets.collect();
        before.clone()
    });
    column()
        .absolute()
        .inset(0.0)
        .hit_test(HitTest::Nothing)
        .accessibility_label(words::map)
        .on_accessibility_step(move |is_nearer| camera.step(if is_nearer { 1.0 } else { -1.0 }))
        .each_value(
            move || sheets.get(),
            move |sheet| ground.sheet(sheet, cover),
        )
}

pub(crate) fn around_the_middle() -> Element {
    column()
        .absolute()
        .size(0.0, 0.0)
        .length(Side::Left, Length::Fraction(0.5))
        .length(Side::Top, Length::Fraction(0.5))
}

// Where it is as large and as upright as it was made, each of its pixels is one of the screen.
pub(crate) fn in_whole_pixels(place: [f64; 2], is_as_made: bool) -> [f32; 2] {
    let scale = f64::from(display_scale());
    let whole = |side: f64| (side * scale).round() / scale;
    place.map(|side| (if is_as_made { whole(side) } else { side }) as f32)
}

fn tile(spot: Spot, source: ImageOf, book: &Book) -> Element {
    let state = signal(ImageState::Loading);
    let known = book.clone();
    effect(move || known.note(spot, state.get() == ImageState::Shown));
    let known = book.clone();
    on_cleanup(move || known.forget(spot));
    image(move || source(spot.tile()))
        .fit(Fit::Fill)
        .image_state(state)
        .keep_loaded()
}

//! Lines and areas on a map: a drawing of what is seen of them, which moves with the map. Another thread
//! makes the next one as the map comes to a rest, and more of it where the map is dragged to.

mod cells;
mod outline;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use aratu_ui::canvas::Stroke;
use aratu_ui::images::placer;
use aratu_ui::{
    Element, HitTest, Memo, Rgba, Signal, background, display_scale, effect, image, memo, one_of,
    signal, sleep, spawn, untrack,
};

use crate::camera::MapCamera;
use crate::ground::{around_the_middle, in_whole_pixels};
use crate::look::Look;
use crate::mercator::Point;
use cells::{Cells, Order, Part, paint};
use outline::Frame;

// In points around what is seen: what is made, and what has to be there.
const MADE: f64 = 144.0;
const NEEDED: f64 = 48.0;
const ZOOMS_UNTIL_NEXT: f64 = 0.5;
const REST: Duration = Duration::from_millis(80);

#[derive(Clone, PartialEq)]
pub(crate) enum Ink {
    Line(Stroke, Rgba),
    Area(Rgba),
}

#[derive(Clone, PartialEq)]
pub(crate) struct Shape {
    pub(crate) points: Vec<Point>,
    pub(crate) ink: Ink,
}

type Shapes = Arc<Vec<Shape>>;

// One with another number has another place, size and turn.
struct Drawing {
    number: u32,
    version: u32,
    shapes: Shapes,
    look: Look,
    cells: Cells,
    parts: Vec<Part>,
}

#[derive(Clone, Copy, PartialEq)]
enum Need {
    Nothing,
    More,
    AtRest,
    Another,
}

fn cells_seen(of: Look, now: Look, room: [f32; 2], around: f64) -> Cells {
    let middle = of.on_screen(now.middle);
    let times = (of.zoom - now.zoom).exp2();
    let (sin, cos) = (of.bearing - now.bearing).sin_cos();
    let [across, down] = room.map(|side| (f64::from(side) / 2.0 + around) * times);
    let reach = [
        across * cos.abs() + down * sin.abs(),
        across * sin.abs() + down * cos.abs(),
    ];
    Cells::of(Frame {
        low: [0, 1].map(|axis| middle[axis] - reach[axis]),
        high: [0, 1].map(|axis| middle[axis] + reach[axis]),
    })
}

fn is_upright(of: Look, now: Look) -> bool {
    (of.zoom, of.bearing) == (now.zoom, now.bearing)
}

impl Need {
    fn of(last: Option<&Drawing>, shapes: &Shapes, look: Look, room: [f32; 2]) -> Self {
        if room[0] <= 0.0 {
            return Self::Nothing;
        }
        let Some(last) = last.filter(|last| Arc::ptr_eq(&last.shapes, shapes)) else {
            return Self::Another;
        };
        let is_there = last.cells.hold(cells_seen(last.look, look, room, NEEDED));
        match (is_upright(last.look, look), is_there) {
            (true, true) => Self::Nothing,
            (true, false) => Self::More,
            (false, true) if (last.look.zoom - look.zoom).abs() < ZOOMS_UNTIL_NEXT => Self::AtRest,
            (false, _) => Self::Another,
        }
    }
}

async fn rest(camera: MapCamera) {
    loop {
        let look = camera.look.get_untracked();
        sleep(REST).await;
        if camera.look.get_untracked() == look {
            return;
        }
    }
}

type Last = Signal<Option<Rc<Drawing>>>;

async fn make_next(camera: MapCamera, shapes: Shapes, last: Last, need: Need) {
    let last_one = last.get_untracked();
    let goes_on = last_one.clone().filter(|_| need == Need::More);
    let now = camera.look.get_untracked();
    let look = goes_on.as_ref().map_or(now, |drawing| drawing.look);
    let order = Order {
        look,
        cells: cells_seen(look, now, camera.room.get_untracked(), MADE),
        made: goes_on.as_ref().map(|drawing| drawing.cells),
        scale: untrack(display_scale),
        place: placer(),
    };
    let (cells, to_draw) = (order.cells, Arc::clone(&shapes));
    let mut parts = background(move || paint(&to_draw, &order)).await;
    if let Some(drawing) = &goes_on {
        parts.extend(
            drawing
                .parts
                .iter()
                .filter(|part| part.is_in(cells))
                .cloned(),
        );
    }
    let is_another = u32::from(goes_on.is_none());
    let drawing = Drawing {
        number: last_one.as_ref().map_or(0, |last| last.number) + is_another,
        version: last_one.map_or(0, |last| last.version) + 1,
        shapes,
        look,
        cells,
        parts,
    };
    last.update(|last| *last = Some(Rc::new(drawing)));
}

fn parts_of(number: u32, last: Last) -> Memo<Vec<Part>> {
    let mut parts = Vec::new();
    memo(move || {
        last.with(|last| {
            if let Some(last) = last.as_ref().filter(|last| last.number == number) {
                parts.clone_from(&last.parts);
            }
        });
        parts.clone()
    })
}

fn sheet(number: u32, last: Last, now: Signal<Look>) -> Element {
    let Some(of) = last.with_untracked(|last| last.as_ref().map(|last| last.look)) else {
        return around_the_middle();
    };
    let parts = parts_of(number, last);
    let part = |part: Signal<Part>| {
        let Part {
            image: shown,
            frame,
            ..
        } = part.get_untracked();
        image(shown)
            .absolute()
            .left(frame.x)
            .top(frame.y)
            .size(frame.w, frame.h)
    };
    around_the_middle()
        .offset(move || {
            let now = now.get();
            let place = now.on_screen(of.middle);
            in_whole_pixels(place, is_upright(of, now))
        })
        .scale(move || (now.get().zoom - of.zoom).exp2() as f32)
        .rotation(move || (of.bearing - now.get().bearing) as f32)
        .each(move || parts.get(), Part::key, part)
}

pub(crate) fn layer(camera: MapCamera, shapes: impl Fn() -> Vec<Shape> + 'static) -> Element {
    let shapes = memo(move || Arc::new(shapes()));
    let last: Last = signal(None);
    let need = memo(move || {
        let (look, room, shapes) = (camera.look.get(), camera.room.get(), shapes.get());
        last.with(|last| {
            let version = last.as_ref().map_or(0, |last| last.version);
            (version, Need::of(last.as_deref(), &shapes, look, room))
        })
    });
    effect(move || {
        let (_, need) = need.get();
        if need == Need::Nothing {
            return;
        }
        spawn(async move {
            if need == Need::AtRest {
                rest(camera).await;
            }
            make_next(camera, shapes.get_untracked(), last, need).await;
        });
    });
    let number = memo(move || last.with(|last| last.as_ref().map_or(0, |last| last.number)));
    let drawing = one_of(number, move |number| sheet(number, last, camera.look));
    drawing.absolute().inset(0.0).hit_test(HitTest::Nothing)
}

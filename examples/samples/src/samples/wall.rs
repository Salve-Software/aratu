//! Cards in two columns, each under the shorter one: a layout that rows and columns do not have.

use std::rc::Rc;

use aratu::arrange::{Arrange, Children, Extent, Room, Size};
use aratu::components::{body, card, page};
use aratu::{Element, column};

const GAP: f32 = 12.0;
const NOTES: [&str; 6] = [
    "Low tide at noon.",
    "The boat leaves at seven, so be at the pier a little before that.",
    "Bring the big thermos.",
    "There were crabs all over the rocks, and every one of them walked away sideways.",
    "Hats, water and something to eat.",
    "She comes later, with the kids.",
];

struct Wall;

impl Wall {
    fn frames(width: f32, children: &mut Children<'_>) -> (Vec<[f32; 4]>, f32) {
        let wide = (width - GAP) / 2.0;
        let mut ends = [0.0_f32; 2];
        let frames = children.all().into_iter().map(|child| {
            let tall = children.size(child, Room::of_width(wide)).height;
            let shorter = usize::from(ends[1] < ends[0]);
            let top = ends[shorter];
            ends[shorter] += tall + GAP;
            [shorter as f32 * (wide + GAP), top, wide, tall]
        });
        let frames = frames.collect();
        (frames, ends[0].max(ends[1]) - GAP)
    }
}

impl Arrange for Wall {
    fn size(&self, room: Room, children: &mut Children<'_>) -> Size {
        let width = match room.width() {
            Extent::Exact(width) | Extent::AtMost(width) => width,
            Extent::Least | Extent::Free => 320.0,
        };
        let (_, height) = Self::frames(width, children);
        Size::new(width, height)
    }

    fn place(&self, _: Room, size: Size, children: &mut Children<'_>) {
        let (frames, _) = Self::frames(size.width, children);
        for (child, frame) in children.all().into_iter().zip(frames) {
            children.place(child, frame);
        }
    }
}

pub(crate) fn sample() -> Element {
    let notes = NOTES.map(|note| card().child(body(note)));
    let wall = column().arrange(Rc::new(Wall)).children(notes);
    page("Notes").child(wall).into()
}

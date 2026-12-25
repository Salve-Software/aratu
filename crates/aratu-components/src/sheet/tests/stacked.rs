//! Sheets over other sheets, as those of UIKit on iOS 27 are.

use aratu_ui::{ElementRef, Headless, Rgba, Signal, column, element_ref, signal};

use super::is_near;
use crate::sheet::look::SheetLook;
use crate::sheet::sheet;

struct Pile {
    app: Headless,
    are_open: [Signal<bool>; 3],
    stops: [Signal<usize>; 3],
    insides: [ElementRef; 3],
}

impl Pile {
    fn new(look: SheetLook) -> Self {
        let are_open = [(); 3].map(|()| signal(false));
        let stops = [(); 3].map(|()| signal(1));
        let insides = [(); 3].map(|()| element_ref());
        let app = Headless::new(400.0, 800.0, 1.0, move || {
            let sheets = [2, 0, 1].map(|at| {
                let sheet = sheet(are_open[at], move || column().reference(insides[at]));
                let sheet = sheet.stops([0.5, 1.0]).at_stop(stops[at]).edge_to_edge();
                sheet.look(look).background(Rgba::WHITE)
            });
            column().fill().background(Rgba::WHITE).children(sheets)
        });
        Self {
            app,
            are_open,
            stops,
            insides,
        }
    }

    fn open(&mut self, count: usize) {
        for is_open in &self.are_open[..count] {
            is_open.set(true);
            self.app.settle();
        }
    }

    // Its left, its top and its width.
    fn place(&self, at: usize) -> [f32; 3] {
        let frame = self.insides[at].frame().expect("an open sheet");
        [frame.x, frame.y, frame.w]
    }

    fn assert_place(&self, at: usize, expected: [f32; 3]) {
        let place = self.place(at);
        let is_right = place
            .iter()
            .zip(expected)
            .all(|(one, other)| is_near(*one, other));
        assert!(is_right, "sheet {at} is at {place:?} and not {expected:?}");
    }

    fn grey_at(&mut self, x: u32, y: u32) -> u8 {
        let picture = self.app.picture();
        let at = (y * picture.width() + x) * 4;
        picture.pixels()[at as usize]
    }
}

#[test]
fn a_sheet_at_its_whole_height_gets_smaller_under_the_next_and_its_top_stays() {
    let mut pile = Pile::new(SheetLook::FLOATING);
    pile.open(2);
    pile.assert_place(0, [16.0, 0.0, 368.0]);
    pile.assert_place(1, [0.0, 10.0, 400.0]);
    pile.are_open[1].set(false);
    pile.app.settle();
    pile.assert_place(0, [0.0, 0.0, 400.0]);
}

#[test]
fn it_gets_smaller_only_as_the_next_one_gets_to_its_whole_height() {
    let mut pile = Pile::new(SheetLook::FLOATING);
    pile.stops[1].set(0);
    pile.open(2);
    pile.assert_place(0, [0.0, 0.0, 400.0]);
    pile.stops[1].set(1);
    for _ in 0..60 {
        pile.app.advance(1.0 / 120.0);
        let [_, _, width] = pile.place(1);
        let wholeness = (width / 400.0 - 0.96) / 0.04;
        let inset = 16.0 * wholeness;
        pile.assert_place(0, [inset, 0.0, 400.0 - 2.0 * inset]);
    }
    pile.assert_place(0, [16.0, 0.0, 368.0]);
}

#[test]
fn a_sheet_below_its_whole_height_stays_where_it_is_under_another() {
    let mut pile = Pile::new(SheetLook::FLOATING);
    pile.stops[0].set(0);
    pile.open(1);
    let alone = pile.place(0);
    pile.open(2);
    pile.assert_place(0, alone);
    pile.assert_place(1, [0.0, 10.0, 400.0]);
}

#[test]
fn only_one_sheet_is_in_sight_over_the_last() {
    let mut pile = Pile::new(SheetLook::FLOATING);
    pile.open(3);
    pile.assert_place(0, [16.0, 10.0, 368.0]);
    pile.assert_place(1, [16.0, 0.0, 368.0]);
    pile.assert_place(2, [0.0, 10.0, 400.0]);
}

#[test]
fn a_sheet_that_closes_between_two_others_makes_none_of_them_jump() {
    let mut pile = Pile::new(SheetLook::FLOATING);
    pile.open(3);
    pile.are_open[1].set(false);
    let mut before = [0, 2].map(|at| pile.place(at));
    for _ in 0..90 {
        pile.app.advance(1.0 / 120.0);
        let now = [0, 2].map(|at| pile.place(at));
        let sides = now.as_flattened().iter().zip(before.as_flattened());
        let jump = sides.map(|(one, other)| (one - other).abs());
        let jump = jump.fold(0.0, f32::max);
        assert!(jump < 1.5, "from {before:?} to {now:?}");
        before = now;
    }
    pile.assert_place(0, [16.0, 0.0, 368.0]);
    pile.assert_place(2, [0.0, 10.0, 400.0]);
}

#[test]
fn the_color_over_the_app_is_there_once_and_that_over_a_sheet_only_on_it() {
    let mut pile = Pile::new(SheetLook::FLOATING);
    let corner = |pile: &mut Pile| pile.grey_at(0, 0);
    assert_eq!(corner(&mut pile), 255);
    pile.open(1);
    assert_eq!((corner(&mut pile), pile.grey_at(200, 5)), (204, 255));
    pile.stops[1].set(0);
    pile.open(2);
    assert_eq!((corner(&mut pile), pile.grey_at(200, 5)), (204, 224));
    pile.stops[1].set(1);
    pile.app.settle();
    assert_eq!((corner(&mut pile), pile.grey_at(200, 5)), (204, 224));
    assert_eq!(pile.grey_at(200, 15), 255);
    pile.are_open[0].set(false);
    pile.app.settle();
    assert_eq!((corner(&mut pile), pile.grey_at(200, 5)), (204, 255));
}

#[test]
fn a_sheet_that_does_not_recede_stays_where_it_is_and_gets_the_color_of_the_next() {
    let mut pile = Pile::new(SheetLook::default());
    pile.open(1);
    let alone = pile.place(0);
    let dimmed = pile.grey_at(0, 0);
    pile.open(2);
    pile.assert_place(0, alone);
    pile.assert_place(1, alone);
    assert!(pile.grey_at(0, 0) < dimmed - 40);
}

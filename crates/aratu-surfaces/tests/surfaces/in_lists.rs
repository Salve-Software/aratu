//! What has a layer of its own in a list goes along as the list scrolls, and is drawn once.

use aratu_scene::{Clip, LayerId, Placement, QuadStyle, Radii, Rect, Rgba, ScrollView, Transform};
use aratu_surfaces::FrameWork;

use crate::window::{HEADER, HEIGHT, WIDTH, Window, row};

const LIST: Rect = Rect::new(0.0, HEADER, WIDTH as f32, HEIGHT as f32 - HEADER);
const ROWS: u32 = 60;
const STEP: f32 = 18.0;
const STEPS: u32 = 100;
const TILES_ON_THE_WAY: u32 = 17;

struct List {
    window: Window,
    base: LayerId,
    rows: Vec<LayerId>,
    place_of: fn(u32, f32) -> Placement,
    tiles_ahead: u32,
}

impl List {
    fn new(place_of: fn(u32, f32) -> Placement) -> Self {
        let mut window = Window::new();
        window.add_page();
        let base = window.scene.push_layer();
        let mut list = Self {
            window,
            base,
            rows: Vec::new(),
            place_of,
            tiles_ahead: 0,
        };
        for at in 0..ROWS {
            let look = QuadStyle::fill(Rgba::rgb(4 * at as u8, 90, 160)).radius(6.0);
            let own = list.add(row(at), look);
            list.rows.push(own);
        }
        list.scroll_to(0.0);
        list
    }

    fn add(&mut self, rect: Rect, look: QuadStyle) -> LayerId {
        let layer = self.window.scene.push_layer();
        self.window.scene[layer].quads.insert(rect, look);
        let view = ScrollView {
            base: self.base,
            scrolls: [false, true],
        };
        self.window.scene.set_scroll_view(layer, Some(view));
        layer
    }

    fn scroll_to(&mut self, scrolled: f32) -> FrameWork {
        let own = along_with_the_list([0.0, -scrolled]);
        self.window.scene[self.base].place(own);
        for (at, layer) in (0..).zip(&self.rows) {
            let place = (self.place_of)(at, -scrolled);
            self.window.scene[*layer].place(place);
        }
        self.window.frame().0
    }

    fn draw_ahead(&mut self) {
        while self.window.tree.prepare().unwrap() {
            self.tiles_ahead += 1;
        }
    }

    // Returns what each step drew, down and back up, with time between them to draw ahead.
    fn scroll(&mut self) -> Vec<FrameWork> {
        let mut step = |step: u32| {
            self.draw_ahead();
            self.scroll_to(STEP * step as f32)
        };
        (1..=STEPS).chain((0..STEPS).rev()).map(&mut step).collect()
    }
}

fn along_with_the_list(offset: [f32; 2]) -> Placement {
    Placement {
        offset,
        clip: Some(LIST.into()),
        ..Placement::default()
    }
}

fn pixels(frames: &[FrameWork]) -> u64 {
    frames.iter().map(|work| work.pixels).sum()
}

fn are_two_groups(frames: &[FrameWork]) -> bool {
    frames.iter().all(|work| work.groups == 2)
}

#[test]
fn rows_in_the_place_of_the_list_are_drawn_ahead() {
    let mut list = List::new(|_, scrolled| along_with_the_list([0.0, scrolled]));
    let frames = list.scroll();
    assert!(are_two_groups(&frames), "the page and the list");
    assert_eq!(pixels(&frames), 0);
    assert!(list.tiles_ahead <= 2 * TILES_ON_THE_WAY, "each one once");
}

#[test]
fn rows_that_are_faded_moved_or_turned_are_drawn_ahead() {
    let mut list = List::new(|at, scrolled| {
        let place = along_with_the_list([0.0, scrolled]);
        let [x, y] = [160.0, row(at).y + scrolled + 19.0];
        match at % 4 {
            0 => Placement {
                opacity: 0.5,
                ..place
            },
            1 => along_with_the_list([-6.0, scrolled]),
            2 => Placement {
                transform: Transform::around([x, y], 1.0, 0.1),
                ..place
            },
            _ => place,
        }
    });
    let frames = list.scroll();
    assert!(are_two_groups(&frames), "the page and the list");
    assert_eq!(pixels(&frames), 0);
}

#[test]
fn a_list_is_not_drawn_with_what_is_under_it_before_it_scrolls() {
    let mut list = List::new(|_, scrolled| along_with_the_list([0.0, scrolled]));
    let under = list.window.scene.insert_layer_under(list.base);
    let look = QuadStyle::fill(Rgba::rgb(210, 250, 210)).radius(8.0);
    list.window.scene[under].quads.insert(LIST, look);
    list.window.scene[under].place(along_with_the_list([0.0, 0.0]));
    list.window.frame();
    let frames = list.scroll();
    assert_eq!(pixels(&frames), 0);
}

#[test]
fn a_button_over_a_list_is_not_drawn_with_it() {
    let mut list = List::new(|_, scrolled| along_with_the_list([0.0, scrolled]));
    let button = list.window.scene.push_layer();
    let look = QuadStyle::fill(Rgba::rgb(220, 60, 20)).radius(20.0);
    let round = Rect::new(260.0, 440.0, 40.0, 40.0);
    list.window.scene[button].quads.insert(round, look);
    list.window.scene[button].set_clip(Some(LIST.into()));
    list.window.frame();
    let frames = list.scroll();
    assert_eq!(pixels(&frames), 0);
}

#[test]
fn a_row_that_a_finger_moves_aside_leaves_the_others_as_they_are() {
    let mut list = List::new(|_, scrolled| along_with_the_list([0.0, scrolled]));
    list.draw_ahead();
    let row = list.rows[4];
    let mut drawn = Vec::new();
    for step in 1..=30 {
        let aside = along_with_the_list([-4.0 * step as f32, 0.0]);
        list.window.scene[row].place(aside);
        drawn.push(list.window.frame().0.pixels);
    }
    assert_eq!(drawn[3..].iter().sum::<u64>(), 0, "{drawn:?}");
}

#[test]
fn cards_with_round_corners_go_with_the_list() {
    let mut list = List::new(|at, scrolled| {
        let own = row(at);
        let own = Clip::rounded(own.at(own.x, own.y + scrolled), Radii::all(12.0));
        Placement {
            offset: [0.0, scrolled],
            clip: Some(own.within(&LIST.into())),
            ..Placement::default()
        }
    });
    assert!(are_two_groups(&list.scroll()), "the page and the list");
}

#[test]
fn a_strip_that_scrolls_to_the_side_in_a_list_has_a_group_of_its_own() {
    let mut list = List::new(|_, scrolled| along_with_the_list([0.0, scrolled]));
    let scene = &mut list.window.scene;
    let strip = scene.push_layer();
    for at in 0..6 {
        let card = Rect::new(10.0 + 130.0 * at as f32, HEADER + 80.0, 120.0, 70.0);
        let look = QuadStyle::fill(Rgba::rgb(200, 40 * at, 90)).radius(9.0);
        scene[strip].quads.insert(card, look);
    }
    let own = Rect::new(0.0, HEADER + 80.0, WIDTH as f32, 70.0);
    scene[strip].set_clip(Some(own.into()));
    let view = ScrollView {
        base: strip,
        scrolls: [true, false],
    };
    scene.set_scroll_view(strip, Some(view));
    let first = list.window.frame().0;
    assert_eq!(first.groups, 3, "the page, the list and the strip");
    list.draw_ahead();
    for step in 1..=20 {
        let aside = -9.0 * step as f32;
        list.window.scene[strip].set_offset([aside, 0.0]);
        let work = list.window.frame().0;
        assert_eq!((work.pixels, work.groups), (0, 3), "at step {step}");
    }
}

#[test]
fn a_table_that_goes_both_ways_is_drawn_ahead_around_it() {
    let mut window = Window::new();
    window.add_page();
    let table = window.scene.push_layer();
    for at in 0..600 {
        let [across, down] = [at % 20, at / 20].map(|at| at as f32);
        let cell = Rect::new(90.0 * across, HEADER + 40.0 * down, 86.0, 36.0);
        let look = QuadStyle::fill(Rgba::rgb(at as u8, 90, 160)).radius(6.0);
        window.scene[table].quads.insert(cell, look);
    }
    window.scene[table].set_clip(Some(LIST.into()));
    let view = ScrollView {
        base: table,
        scrolls: [true, true],
    };
    window.scene.set_scroll_view(table, Some(view));
    window.frame();
    for step in (1..=20).chain((0..20).rev()) {
        while window.tree.prepare().unwrap() {}
        let [across, down] = [-31.0, -18.0].map(|by| by * step as f32);
        window.scene[table].set_offset([across, down]);
        let work = window.frame().0;
        assert_eq!((work.pixels, work.groups), (0, 2), "at step {step}");
    }
}

#[test]
fn a_hundred_strips_share_the_groups_that_a_system_can_move() {
    let mut window = Window::new();
    window.add_page();
    for at in 0..120 {
        let strip = window.scene.push_layer();
        let long = Rect::new(0.0, 4.0 * at as f32, 700.0, 3.0);
        window.scene[strip]
            .quads
            .insert(long, QuadStyle::fill(Rgba::BLACK).radius(1.0));
        let own = Rect { w: 320.0, ..long };
        window.scene[strip].set_clip(Some(own.into()));
        let view = ScrollView {
            base: strip,
            scrolls: [true, false],
        };
        window.scene.set_scroll_view(strip, Some(view));
    }
    let (work, _) = window.frame();
    assert!((100..=101).contains(&work.groups), "{}", work.groups);
}

#[test]
fn a_strip_that_nobody_told_of_has_a_group_of_its_own_too() {
    let mut window = Window::new();
    window.add_page();
    let (list, _) = window.add_list(4);
    for step in 0..4 {
        window.scene[list].set_offset([0.0, 9.0 * step as f32]);
        window.frame();
    }
    let strip = window.scene.push_layer();
    let long = Rect::new(0.0, HEADER + 60.0, 900.0, 80.0);
    let look = QuadStyle::fill(Rgba::rgb(20, 160, 90)).radius(9.0);
    window.scene[strip].quads.insert(long, look);
    let own = Rect { w: 320.0, ..long };
    window.scene[strip].set_clip(Some(own.into()));
    let (work, _) = window.frame();
    assert_eq!(work.groups, 3, "the page, the list and the strip");
    window.scene[strip].set_offset([-30.0, 0.0]);
    assert_eq!(window.frame().0.pixels, 0);
}

#[test]
fn a_list_that_faded_goes_as_one_once_it_is_whole_again() {
    let mut list = List::new(|_, scrolled| along_with_the_list([0.0, scrolled]));
    let mut fade_to = |opacity: f32| {
        for layer in list.rows.iter().chain([&list.base]) {
            list.window.scene[*layer].set_opacity(opacity);
        }
        list.window.frame().0.groups
    };
    fade_to(0.4);
    assert!(fade_to(0.7) > 2, "each row fades by itself");
    assert_eq!(fade_to(1.0), 2, "the page and the list");
}

#[test]
fn a_list_beside_the_window_has_no_group_yet() {
    let mut list = List::new(|_, scrolled| Placement {
        offset: [WIDTH as f32, scrolled],
        clip: Some(LIST.at(WIDTH as f32, LIST.y).into()),
        ..Placement::default()
    });
    let there = (list.place_of)(0, 0.0);
    list.window.scene[list.base].place(there);
    assert_eq!(list.window.frame().0.groups, 1, "the page");
}

#[test]
fn what_goes_its_own_way_is_not_drawn_before_it_is_in_sight() {
    let mut list = List::new(|_, scrolled| along_with_the_list([0.0, scrolled]));
    let side = list.window.scene.push_layer();
    let whole = Rect::new(-300.0, 0.0, 280.0, HEIGHT as f32);
    let look = QuadStyle::fill(Rgba::rgb(20, 20, 60)).radius(20.0);
    list.window.scene[side].quads.insert(whole, look);
    let frames = list.scroll();
    assert!(are_two_groups(&frames), "the page and the list");
    assert_eq!(pixels(&frames), 0);
    for step in 1..=10 {
        list.window.scene[side].set_offset([2.0 * step as f32, 0.0]);
        assert_eq!(list.window.frame().0.pixels, 0, "at step {step}");
    }
    list.window.scene[side].set_offset([60.0, 0.0]);
    let work = list.window.frame().0;
    assert_eq!(work.groups, 3, "it is on the move");
}

#[test]
fn a_layer_that_comes_to_a_page_on_the_move_goes_with_it() {
    let mut window = Window::new();
    window.add_page();
    let [page, note] = [(); 2].map(|()| window.scene.push_layer());
    let look = QuadStyle::fill(Rgba::rgb(250, 240, 200)).radius(4.0);
    let whole = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    let small = Rect::new(60.0, 60.0, 80.0, 40.0);
    window.scene[page].quads.insert(whole, look);
    window.scene[note].quads.insert(small, look);
    window.scene[note].set_opacity(0.5);
    window.frame();
    let mut layers = vec![page, note];
    for step in 1..=8 {
        if step == 5 {
            let late = window.scene.push_layer();
            window.scene[late].quads.insert(row(4), look);
            layers.push(late);
        }
        for layer in &layers {
            window.scene[*layer].set_offset([10.0 * step as f32, 0.0]);
        }
        let (work, _) = window.frame();
        assert_eq!(work.groups, 2, "at step {step}");
    }
}

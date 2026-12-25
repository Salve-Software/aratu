//! Round corners: a card takes its own along as its list scrolls, and those of a list stay where they
//! are in the window.

use aratu_scene::{Clip, Corners, LayerId, Placement, QuadStyle, Rect, Rgba};

use crate::window::{HEADER, HEIGHT, WIDTH, Window};

const LIST: Rect = Rect::new(20.0, HEADER, 200.0, 240.0);
const CARD: Rect = Rect::new(30.0, HEADER + 40.0, 180.0, 90.0);
const RADIUS: f32 = 16.0;

fn add_list(window: &mut Window, radius: f32) -> LayerId {
    let list = window.scene.push_layer();
    let quads = &mut window.scene[list].quads;
    for at in 0..60 {
        let row = Rect::new(LIST.x, LIST.y + 40.0 * at as f32, LIST.w, 38.0);
        quads.insert(row, QuadStyle::fill(Rgba::rgb(0, 0, 160)).radius(6.0));
    }
    let clip = Clip::rounded(LIST, radius, Corners::ALL);
    window.scene[list].set_clip(Some(clip));
    list
}

fn pixels_drawn_as_a_card_scrolls(radius: f32) -> u64 {
    let mut window = Window::new();
    window.add_page();
    let list = add_list(&mut window, 0.0);
    let card = window.scene.push_layer();
    let larger = Rect::new(CARD.x - 5.0, CARD.y - 5.0, CARD.w + 10.0, CARD.h + 10.0);
    let paper = QuadStyle::fill(Rgba::rgb(200, 210, 60));
    window.scene[card].quads.insert(larger, paper);
    let mut drawn = 0;
    for frame in 0..14 {
        let up = -2.0 * frame as f32;
        window.scene[list].set_offset([0.0, up]);
        let own = Clip::rounded(CARD.at(CARD.x, CARD.y + up), radius, Corners::ALL);
        window.scene[card].place(Placement {
            offset: [0.0, up],
            clip: Some(own.within(&LIST.into())),
            ..Placement::default()
        });
        let (work, _) = window.frame();
        drawn += if frame > 3 { work.pixels } else { 0 };
    }
    drawn
}

#[test]
fn a_card_with_round_corners_costs_what_a_square_one_does() {
    let [square, round] = [0.0, RADIUS].map(pixels_drawn_as_a_card_scrolls);
    assert_eq!(round, square);
}

#[test]
fn a_list_with_round_corners_is_drawn_only_along_its_edges_as_it_scrolls() {
    let mut window = Window::new();
    window.add_page();
    let list = add_list(&mut window, RADIUS);
    for frame in 0..14 {
        window.scene[list].set_offset([0.0, -6.0 * frame as f32]);
        let (work, _) = window.frame();
        let edges = 2.0 * (RADIUS + 6.0 + 1.0) * LIST.w;
        assert!(
            frame < 3 || work.pixels <= edges as u64,
            "{} pixels in frame {frame}",
            work.pixels
        );
    }
}

#[test]
fn the_corners_of_a_list_stay_while_it_scrolls_by_half_pixels() {
    let mut window = Window::new();
    window.add_page();
    let list = window.scene.push_layer();
    let tall = Rect::new(0.0, 0.0, WIDTH as f32, 4_000.0);
    let ink = QuadStyle::fill(Rgba::BLACK);
    window.scene[list].quads.insert(tall, ink);
    let clip = Clip::rounded(LIST, RADIUS, Corners::ALL);
    window.scene[list].set_clip(Some(clip));
    let mut first = None;
    for frame in 0..30 {
        window.scene[list].set_offset([0.0, 2.5 * frame as f32 - 90.0]);
        window.frame();
        let shown = window.tree.compositor().picture([WIDTH, HEIGHT]);
        let first = first.get_or_insert_with(|| shown.clone());
        assert!(*first == shown, "it moved in frame {frame}");
    }
}

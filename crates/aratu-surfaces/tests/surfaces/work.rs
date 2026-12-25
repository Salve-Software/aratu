//! What a frame draws, counted in pixels, and what it tells the compositor.

use aratu_scene::{Image, ImageStyle, QuadStyle, Rect, Rgba, TexelRegion};
use aratu_surfaces::{Compositor, tile_size};

use crate::screen::Counts;
use crate::window::{HEIGHT, TILE_PIXELS, WIDTH, Window, row};

const ROW_WIDTH: u64 = 300;
const TILE_ROWS: u64 = 128;

#[test]
fn a_page_of_one_color_takes_no_buffer() {
    let mut window = Window::new();
    window.add_page();
    let (work, told) = window.frame();
    assert_eq!((work.pixels, told.buffers), (0, 0));
    assert_eq!(window.tree.compositor().shown_buffers(), 0);
    let (_, told) = window.frame();
    assert_eq!(told, Counts::default(), "nothing changed");
}

#[test]
fn buffers_made_before_there_is_a_window_are_the_first_to_be_used() {
    let mut window = Window::new();
    let size = tile_size([WIDTH, HEIGHT]);
    for _ in 0..2 {
        let Ok(buffer) = window.tree.compositor_mut().create_buffer(size);
        window.tree.stock(size, buffer);
    }
    window.add_page();
    window.add_list(100);
    let (work, told) = window.frame();
    assert_eq!(work.pixels, 3 * TILE_ROWS * ROW_WIDTH);
    assert_eq!(told.buffers, 1, "two of three were there");
}

#[test]
fn a_page_that_opens_after_a_touch_finds_its_buffers_made() {
    let mut window = Window::new();
    window.add_page();
    window.add_list(100);
    window.frame();
    let Ok(()) = window.tree.rest();

    window.tree.compositor_mut().counts = Counts::default();
    while let Ok(true) = window.tree.stock_up() {}
    let whole_window = window.tree.compositor().counts.buffers;
    assert_eq!(whole_window, 4);
    let page = window.scene.push_layer();
    window.scene[page].set_opacity(0.9);
    let quads = &mut window.scene[page].quads;
    for at in 0..7 {
        quads.insert(row(at), QuadStyle::fill(Rgba::WHITE).radius(6.0));
    }
    let (work, told) = window.frame();
    let height = 7 * 40 - 2;
    assert!((2 * TILE_ROWS..3 * TILE_ROWS).contains(&height));
    assert!(work.pixels >= height * 300);
    assert_eq!(told.buffers, 0, "none is waited for");

    let Ok(()) = window.tree.rest();
    let kept = window.tree.compositor().kept_buffers();
    while let Ok(true) = window.tree.stock_up() {}
    assert_eq!(window.tree.compositor().kept_buffers(), kept + 4);
    let Ok(()) = window.tree.rest();
    assert_eq!(window.tree.compositor().kept_buffers(), kept, "none came");
}

#[test]
fn what_is_drawn_before_there_is_a_window_only_has_to_be_shown_in_it() {
    let mut window = Window::new();
    window.add_page();
    window.add_list(100);
    let (work, told) = window.draw_without_showing();
    assert_eq!(work.pixels, 3 * TILE_ROWS * ROW_WIDTH);
    let buffers_only = Counts {
        buffers: 3,
        ..Counts::default()
    };
    assert_eq!(told, buffers_only);
    let (work, told) = window.frame();
    assert_eq!((work.pixels, told.buffers), (0, 0));
}

#[test]
fn a_change_is_drawn_over_what_was_never_shown() {
    let mut window = Window::new();
    window.add_page();
    let (list, rows) = window.add_list(100);
    window.draw_without_showing();
    let quads = &mut window.scene[list].quads;
    quads.set_style(rows[0], QuadStyle::fill(Rgba::WHITE));
    let (work, told) = window.draw_without_showing();
    assert!(work.pixels < TILE_PIXELS, "one row changed");
    assert_eq!(told.buffers, 0);
    window.frame();
}

#[test]
fn a_scrolled_list_draws_only_the_tiles_that_come() {
    let mut window = Window::new();
    window.add_page();
    let (list, _) = window.add_list(100);
    let (work, _) = window.frame();
    assert_eq!(work.pixels, 3 * TILE_ROWS * ROW_WIDTH, "what is in sight");

    let mut drawn = 0;
    for step in 1..=64 {
        window.scene[list].set_offset([0.0, -4.0 * step as f32]);
        let (work, told) = window.frame();
        assert_eq!(told.placed, 1, "the group moves");
        drawn += work.pixels;
        assert!(told.shown <= 2, "one tile comes and one leaves");
    }
    let most = 2 * TILE_ROWS * ROW_WIDTH;
    assert!(drawn <= most, "256 pixels are two tiles: {drawn}");
}

#[test]
fn tiles_drawn_before_they_come_in_sight_leave_the_frame_nothing_to_draw() {
    let mut window = Window::new();
    window.add_page();
    let (list, _) = window.add_list(100);
    window.frame();
    for step in 1..=64 {
        while let Ok(true) = window.tree.prepare() {}
        window.scene[list].set_offset([0.0, -4.0 * step as f32]);
        let (work, _) = window.frame();
        assert_eq!(work.pixels, 0, "at step {step}");
    }
    let made = window.tree.compositor().counts.buffers;
    assert_eq!(made, 0, "the buffers of the tiles that left are used again");
}

#[test]
fn a_tile_that_changes_in_every_frame_uses_new_buffers_only_at_first() {
    let mut window = Window::new();
    window.add_page();
    let (list, rows) = window.add_list(9);
    let mut change = |step: u8| {
        let color = Rgba::rgb(200, step, 0);
        let quads = &mut window.scene[list].quads;
        quads.set_style(rows[0], QuadStyle::fill(color));
        window.frame().0
    };
    let frames: Vec<_> = (0..12).map(&mut change).collect();
    let first_uses: Vec<_> = frames.iter().map(|work| work.first_uses).collect();
    let (at_first, later) = first_uses.split_at(4);
    assert!(at_first.iter().sum::<usize>() >= 3, "{at_first:?}");
    assert_eq!(later, [0; 8]);
    let few = frames[4..].iter().all(|work| work.pixels < TILE_PIXELS / 2);
    assert!(few, "and then only the row is drawn");
}

#[test]
fn what_changes_out_of_sight_in_a_tile_is_drawn_between_frames() {
    let mut window = Window::new();
    window.add_page();
    let (list, rows) = window.add_list(100);
    window.frame();
    for offset in [-20.0, -40.0] {
        window.scene[list].set_offset([0.0, offset]);
        window.frame();
        while let Ok(true) = window.tree.prepare() {}
    }

    let (top, tile_end) = (row(11).y, 5.0 * 128.0);
    assert!(top - 40.0 > HEIGHT as f32 && top < tile_end, "not in sight");
    let quads = &mut window.scene[list].quads;
    quads.set_style(rows[11], QuadStyle::fill(Rgba::WHITE));
    let (work, told) = window.frame();
    assert_eq!((work.pixels, told.buffers), (0, 0));

    assert!(matches!(window.tree.prepare(), Ok(true)));
    window.scene[list].set_offset([0.0, -100.0]);
    let (work, told) = window.frame();
    assert_eq!((work.pixels, told.shown), (0, 1), "it was there already");
}

#[test]
fn a_row_that_changes_is_drawn_alone() {
    let mut window = Window::new();
    window.add_page();
    let (list, rows) = window.add_list(9);
    window.frame();
    let red = QuadStyle::fill(Rgba::rgb(200, 0, 0)).radius(6.0);
    let black = QuadStyle::fill(Rgba::BLACK).radius(6.0);
    let mut change = |style| {
        window.scene[list].quads.set_style(rows[1], style);
        window.frame()
    };
    change(red);
    for style in [black, red, black] {
        let (work, told) = change(style);
        let row = 304 * 42;
        assert!(work.pixels <= row, "{} pixels for {row}", work.pixels);
        assert_eq!((told.shown, told.buffers), (1, 0), "two buffers take turns");
    }
}

#[test]
fn a_line_that_is_written_in_a_picture_is_drawn_alone() {
    let mut window = Window::new();
    let page = window.add_page();
    let image = Image::new(200, 100, vec![0; 200 * 100 * 4]).expect("four bytes a texel");
    let image = window.scene.images.insert(image);
    let style = ImageStyle::new(image.slot(), [0, 0, 200, 100]);
    let rect = Rect::new(20.0, 10.0, 200.0, 100.0);
    window.scene[page].pictures.insert(rect, style);
    window.frame();
    let mut drawn = Vec::new();
    for step in 0..12 {
        let region = TexelRegion::from([step * 15, 40, 12, 6]);
        let row = [200, 0, 0, 255].repeat(12);
        assert!(window.scene.images.update(image, region, [&row[..]; 6]));
        drawn.push(window.frame().0.pixels);
    }
    let last_two = (12 + 15 + 2) * (6 + 2);
    let is_small = |pixels: &u64| *pixels <= last_two;
    assert!(
        drawn[1..].iter().all(is_small),
        "two buffers take turns: {drawn:?}"
    );
}

#[test]
fn a_row_is_drawn_alone_also_when_the_system_reads_buffers_for_longer() {
    let mut window = Window::new();
    window.tree.compositor_mut().frames_held = 1;
    window.add_page();
    let (list, rows) = window.add_list(9);
    window.frame();
    let (mut drawn, mut made) = (Vec::new(), 0);
    for shade in 1..=8 {
        let style = QuadStyle::fill(Rgba::rgb(20 * shade, 0, 0)).radius(6.0);
        window.scene[list].quads.set_style(rows[1], style);
        let (work, told) = window.frame();
        drawn.push(work.pixels);
        made += told.buffers;
    }
    let row = 304 * 42;
    assert!(drawn[2..].iter().all(|pixels| *pixels <= row), "{drawn:?}");
    assert_eq!(made, 2, "three buffers take turns");
}

#[test]
fn a_clock_is_drawn_alone_also_when_the_screen_rests_between_its_ticks() {
    let mut window = Window::new();
    window.add_page();
    let (list, rows) = window.add_list(9);
    window.frame();
    let Ok(()) = window.tree.rest();
    let shown = window.tree.compositor().shown_buffers();
    assert_eq!(window.tree.compositor().kept_buffers(), shown);

    let mut drawn = Vec::new();
    for tick in 1..=4 {
        let style = QuadStyle::fill(Rgba::rgb(20 * tick, 0, 0)).radius(6.0);
        window.scene[list].quads.set_style(rows[1], style);
        let (work, _) = window.frame();
        drawn.push(work.pixels);
        window.frame();
        let Ok(()) = window.tree.rest();
        assert_eq!(window.tree.compositor().kept_buffers(), shown + 1);
    }
    let row = 304 * 42;
    assert!(drawn[1..].iter().all(|pixels| *pixels <= row), "{drawn:?}");
}

#[test]
fn a_field_that_the_layout_moves_with_its_text_stays_in_the_page() {
    let mut window = Window::new();
    let page = window.add_page();
    let field = window.scene.push_layer();
    let box_at = |y: f32| Rect::new(20.0, y, 280.0, 40.0);
    let text_at = |y: f32| Rect::new(30.0, y + 12.0, 90.0, 16.0);
    let white = QuadStyle::fill(Rgba::WHITE).radius(8.0);
    let own = window.scene[page].quads.insert(box_at(420.0), white);
    let text = (window.scene[field].quads).insert(text_at(420.0), QuadStyle::fill(Rgba::BLACK));
    window.scene[field].set_clip(Some(box_at(420.0).into()));
    window.frame();
    for step in 1..=20 {
        let y = 420.0 - 9.0 * step as f32;
        window.scene[page].quads.set_rect(own, box_at(y));
        window.scene[field].quads.set_rect(text, text_at(y));
        window.scene[field].set_clip(Some(box_at(y).into()));
        let (work, _) = window.frame();
        assert_eq!(work.groups, 1, "nothing would be saved at step {step}");
    }
}

#[test]
fn a_screen_that_slides_away_is_drawn_once_more_at_most() {
    let mut window = Window::new();
    window.add_page();
    let screen = window.add_page();
    let line = Rect::new(20.0, 30.0, 100.0, 4.0);
    window.scene[screen]
        .quads
        .insert(line, QuadStyle::fill(Rgba::BLACK));
    window.frame();
    let mut drawn = 0;
    for step in 1..=40 {
        window.scene[screen].set_offset([8.0 * step as f32, 0.0]);
        window.scene[screen].set_opacity(1.0 - step as f32 / 50.0);
        let (work, _) = window.frame();
        drawn += work.pixels;
        assert!(
            step == 1 || work.pixels == 0,
            "step {step} drew {}",
            work.pixels
        );
    }
    assert!(drawn <= TILE_PIXELS, "only the tile with the line: {drawn}");
}

#[test]
fn a_small_thing_that_moves_gets_a_surface_after_two_steps() {
    let mut window = Window::new();
    window.add_page();
    let thumb = window.scene.push_layer();
    let round = QuadStyle::fill(Rgba::BLACK).radius(10.0);
    (window.scene[thumb].quads).insert(Rect::new(40.0, 40.0, 20.0, 20.0), round);
    window.frame();
    let mut groups = Vec::new();
    for step in 1..=6 {
        window.scene[thumb].set_offset([3.0 * step as f32, 0.0]);
        let (work, _) = window.frame();
        groups.push(work.groups);
        assert!(
            step < 3 || work.pixels == 0,
            "step {step} drew {}",
            work.pixels
        );
    }
    assert_eq!(groups, [1, 2, 2, 2, 2, 2]);

    window.frame();
    let Ok(()) = window.tree.rest();
    assert_eq!(window.frame().0.groups, 1, "it is part of the page again");
}

#[test]
fn a_layer_over_a_list_is_not_cut_with_it() {
    let mut window = Window::new();
    window.add_page();
    let (list, _) = window.add_list(100);
    let over = window.scene.push_layer();
    let badge = QuadStyle::fill(Rgba::rgb(0, 90, 200)).radius(20.0);
    (window.scene[over].quads).insert(Rect::new(250.0, 100.0, 40.0, 60.0), badge);
    window.frame();
    for step in 1..=5 {
        window.scene[list].set_offset([0.0, -30.0 * step as f32]);
        let (work, _) = window.frame();
        assert_eq!(work.groups, 3, "the page, the list and what is over it");
    }
}

#[test]
fn a_scene_shown_by_something_else_for_a_while_comes_back_as_it_is_now() {
    let mut window = Window::new();
    window.add_page();
    let (list, rows) = window.add_list(100);
    window.frame();

    window.tree.clear();
    assert_eq!(window.tree.compositor().shown_tiles(), 0);
    let red = QuadStyle::fill(Rgba::rgb(200, 0, 0));
    window.scene[list].quads.set_style(rows[4], red);
    window.follow();
    window.scene[list].set_offset([0.0, -70.0]);
    let (work, _) = window.frame();
    assert!(work.pixels > 2 * TILE_PIXELS, "all that is in sight");
}

#[test]
fn a_box_drawn_elsewhere_twice_before_it_shows_is_in_one_place() {
    let mut window = Window::new();
    let layer = window.scene.push_layer();
    let place = |x: f32, y: f32| Rect::new(x, y, 20.0, 20.0);
    let black = QuadStyle::fill(Rgba::BLACK).radius(4.0);
    let quad = window.scene[layer].quads.insert(place(10.0, 10.0), black);
    window.frame();
    let quads = &mut window.scene[layer].quads;
    quads.set_rect(quad, place(60.0, 10.0));
    window.draw_without_showing();
    let quads = &mut window.scene[layer].quads;
    quads.set_rect(quad, place(10.0, 300.0));
    window.frame();
    assert_eq!(
        window.tree.compositor().shown_tiles(),
        2,
        "and the backdrop"
    );
}

#[test]
fn a_box_that_grows_is_drawn_again_near_the_edge_that_moved() {
    let mut window = Window::new();
    window.add_page();
    let panel = window.scene.push_layer();
    let shade = QuadStyle::shadow(Rgba::new(0, 0, 0, 60), 10.0).radius(16.0);
    let paper = QuadStyle::fill(Rgba::WHITE).radius(16.0);
    let line = QuadStyle::fill(Rgba::BLACK);
    let quads = &mut window.scene[panel].quads;
    let sheet = Rect::new(20.0, 100.0, 280.0, 200.0);
    let parts = [shade, paper].map(|style| quads.insert(sheet, style));
    for at in 0..5 {
        quads.insert(Rect::new(40.0, 120.0 + 30.0 * at as f32, 200.0, 10.0), line);
    }
    window.frame();
    let mut grow = |step: u32| {
        let quads = &mut window.scene[panel].quads;
        let grown = Rect {
            h: 200.0 + 3.0 * step as f32,
            ..sheet
        };
        for part in parts {
            quads.set_rect(part, grown);
        }
        window.frame().0
    };
    let frames: Vec<_> = (1..=12).map(&mut grow).collect();
    let (corner, blurred, steps_of_a_buffer) = (16, 15, 4 * 3);
    let rows = blurred + corner + blurred + steps_of_a_buffer + 4;
    for work in &frames[4..] {
        assert!(work.pixels <= rows * u64::from(WIDTH), "{}", work.pixels);
    }
}

#[test]
fn a_box_that_goes_on_growing_takes_few_new_buffers() {
    let mut window = Window::new();
    window.tree.compositor_mut().frames_held = 1;
    let layer = window.scene.push_layer();
    let round = QuadStyle::fill(Rgba::BLACK).radius(6.0);
    let bar = |width: u32| Rect::new(0.0, 70.0, width as f32, 12.0);
    let quad = window.scene[layer].quads.insert(bar(20), round);
    let mut resize = |widths: &mut dyn Iterator<Item = u32>| {
        let made = widths.map(|width| {
            window.scene[layer].quads.set_rect(quad, bar(width));
            window.frame().1.buffers
        });
        made.sum::<u32>()
    };
    let (three_buffers, sizes) = (3, [64, 256, 320].len() as u32);
    assert_eq!(resize(&mut (21..=300).step_by(3)), three_buffers * sizes);
    resize(&mut (20..300).rev().step_by(3));
    assert_eq!(resize(&mut (21..=300).step_by(3)), 0, "they are used again");
}

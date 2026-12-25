//! Tiles that another thread draws before they come in sight.

use aratu_scene::{QuadId, QuadStyle, Rgba};

use crate::window::{HEIGHT, Window, row};

const ROW_PIXELS: u64 = 304 * 42;
const TILE_PIXELS: u64 = 300 * 128;

#[test]
fn tiles_drawn_before_they_come_in_sight_leave_the_frame_nothing_to_draw() {
    let mut window = Window::new();
    window.add_page();
    let (list, _) = window.add_list(100);
    window.frame();
    for step in 1..=64 {
        while window.tree.prepare().unwrap() {}
        window.scene[list].set_offset([0.0, -4.0 * step as f32]);
        let (work, _) = window.frame();
        assert_eq!(work.pixels, 0, "at step {step}");
    }
    let made = window.tree.compositor().counts.buffers;
    assert_eq!(made, 0, "the buffers of the tiles that left are used again");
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
        while window.tree.prepare().unwrap() {}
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

fn list_whose_next_tile_is_on_its_way() -> (Window, impl Fn(&mut Window, f32), Vec<QuadId>) {
    let mut window = Window::new();
    window.add_page();
    let (list, rows) = window.add_list(100);
    window.frame();
    window.tree.compositor_mut().is_slow = true;
    assert!(window.tree.prepare().unwrap(), "one tile is drawn");
    assert!(window.tree.prepare().unwrap(), "it takes its time");
    let scroll_to = move |window: &mut Window, down: f32| {
        window.scene[list].set_offset([0.0, -down]);
    };
    (window, scroll_to, rows)
}

#[test]
fn a_tile_that_comes_in_sight_while_it_is_drawn_is_waited_for() {
    let (mut window, scroll_to, _) = list_whose_next_tile_is_on_its_way();
    scroll_to(&mut window, 60.0);
    assert_eq!(window.frame().0.pixels, 0, "the other thread drew it");
}

#[test]
fn what_changes_in_a_tile_while_it_is_drawn_is_drawn_after_it() {
    let (mut window, scroll_to, rows) = list_whose_next_tile_is_on_its_way();
    let list = window.scene.order()[1];
    let red = QuadStyle::fill(Rgba::rgb(200, 0, 0)).radius(6.0);
    window.scene[list].quads.set_style(rows[10], red);
    assert_eq!(window.frame().0.pixels, 0, "it is out of sight");
    scroll_to(&mut window, 60.0);
    let drawn = window.frame().0.pixels;
    assert!((1..=ROW_PIXELS).contains(&drawn), "{drawn} pixels");
}

#[test]
fn the_buffer_of_a_tile_that_left_while_it_was_drawn_goes_to_another() {
    let (mut window, scroll_to, _) = list_whose_next_tile_is_on_its_way();
    scroll_to(&mut window, 2_000.0);
    window.frame();
    let buffers = window.tree.compositor().kept_buffers();
    window.tree.compositor_mut().is_slow = false;
    while window.tree.prepare().unwrap() {}
    scroll_to(&mut window, 2_060.0);
    assert_eq!(window.frame().0.pixels, 0);
    assert!(window.tree.compositor().kept_buffers() <= buffers + 2);
}

#[test]
fn a_tile_that_another_thread_fails_to_draw_is_drawn_once_it_is_in_sight() {
    let (mut window, scroll_to, _) = list_whose_next_tile_is_on_its_way();
    let compositor = window.tree.compositor_mut();
    (compositor.is_slow, compositor.fails_next) = (false, true);
    window.tree.prepare().unwrap_err();
    scroll_to(&mut window, 60.0);
    assert_eq!(window.frame().0.pixels, TILE_PIXELS);
}

#[test]
fn a_tile_that_only_lost_its_last_rows_needs_no_other_thread() {
    let (mut window, _, rows) = list_whose_next_tile_is_on_its_way();
    window.tree.compositor_mut().is_slow = false;
    while window.tree.prepare().unwrap() {}
    let list = window.scene.order()[1];
    for row in &rows[11..] {
        window.scene[list].quads.remove(*row);
    }
    window.frame();
    assert!(!window.tree.prepare().unwrap());
}

#[test]
fn a_scene_that_something_else_shows_keeps_no_buffer() {
    let (mut window, _, rows) = list_whose_next_tile_is_on_its_way();
    window.tree.compositor_mut().is_slow = false;
    while window.tree.prepare().unwrap() {}
    let list = window.scene.order()[1];
    let red = QuadStyle::fill(Rgba::rgb(200, 0, 0));
    window.scene[list].quads.set_style(rows[10], red);
    window.frame();
    window.tree.compositor_mut().is_slow = true;
    assert!(window.tree.prepare().unwrap(), "the row is drawn again");
    window.tree.clear();
    assert_eq!(window.tree.compositor().kept_buffers(), 0);
    window.frame();
}

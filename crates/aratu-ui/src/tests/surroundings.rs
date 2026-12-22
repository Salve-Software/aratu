//! What follows the system: its appearance, the size of texts, and where the app stands.

use std::rc::Rc;

use aratu_scene::Scene;

use super::{BLUE, GREEN, RED, quad_at};
use crate::host::{access, mounting, placing, surroundings};
use crate::{Appearance, Life, appearance, column, life, signal, text, text_area, text_scale};

#[test]
fn a_color_that_reads_the_appearance_follows_it_from_the_first_frame() {
    let mut scene = Scene::new();
    let shade = || match appearance() {
        Appearance::Light => GREEN,
        Appearance::Dark => BLUE,
    };
    let edge = move || match appearance() {
        Appearance::Light => RED,
        Appearance::Dark => GREEN,
    };
    surroundings::set_appearance(Appearance::Dark);
    let root = column().fill().background(shade).border(2.0, edge);
    mounting::mount(&mut scene, root);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    let style = quad_at(&scene, 50.0, 50.0).1;
    assert_eq!((style.fill, style.border_color), (BLUE, GREEN));

    surroundings::set_appearance(Appearance::Light);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    let style = quad_at(&scene, 50.0, 50.0).1;
    assert_eq!((style.fill, style.border_color), (GREEN, RED));
}

/// The heights of the texts read on the screen, and of the field.
fn heights() -> Vec<f32> {
    access::access().iter().map(|read| read.frame[3]).collect()
}

#[test]
fn texts_are_as_large_as_the_user_asks_from_the_first_frame() {
    let mut scene = Scene::new();
    let written = signal(String::new());
    let root = column().child(text("Crab").font_size(20.0)).child(
        text_area(written)
            .line_height(20.0)
            .min_lines(3)
            .placeholder("Notes"),
    );
    surroundings::set_text_scale(1.5);
    mounting::mount(&mut scene, root);
    placing::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(
        heights(),
        [38.0, 90.0],
        "25 and 20 points a line, half again"
    );

    surroundings::set_text_scale(1.0);
    placing::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(heights(), [25.0, 60.0]);
    assert_eq!(text_scale(), 1.0);
}

#[test]
fn what_reads_where_the_app_stands_runs_again_when_it_moves() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, column());
    let heard = Rc::new(std::cell::RefCell::new(Vec::new()));
    let told = Rc::clone(&heard);
    let _watch = aratu_reactive::effect(move || told.borrow_mut().push(life()));
    for now in [Life::Inactive, Life::Inactive, Life::Hidden, Life::Active] {
        surroundings::set_life(&mut scene, now);
    }
    assert_eq!(
        *heard.borrow(),
        [Life::Active, Life::Inactive, Life::Hidden, Life::Active]
    );
}

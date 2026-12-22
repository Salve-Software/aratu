use std::rc::Rc;

use aratu_scene::Scene;

use super::{BLUE, GREEN, RED, quad_at};
use crate::host::{access, environment, flush, mounting};
use crate::{
    AppState, Appearance, app_state, appearance, column, signal, text, text_area, text_scale,
};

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
    environment::set_appearance(Appearance::Dark);
    let root = column().fill().background(shade).border(2.0, edge);
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let style = quad_at(&scene, 50.0, 50.0).1;
    assert_eq!((style.fill, style.border_color), (BLUE, GREEN));

    environment::set_appearance(Appearance::Light);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let style = quad_at(&scene, 50.0, 50.0).1;
    assert_eq!((style.fill, style.border_color), (GREEN, RED));
}

fn heights() -> Vec<f32> {
    access::elements()
        .iter()
        .map(|read| read.frame[3])
        .collect()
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
    environment::set_text_scale(1.5);
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(
        heights(),
        [38.0, 90.0],
        "25 and 20 points a line, half again"
    );

    environment::set_text_scale(1.0);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(heights(), [25.0, 60.0]);
    assert_eq!(text_scale(), 1.0);
}

#[test]
fn what_reads_where_the_app_stands_runs_again_when_it_moves() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, column());
    let heard = Rc::new(std::cell::RefCell::new(Vec::new()));
    let told = Rc::clone(&heard);
    let _watch = aratu_reactive::effect(move || told.borrow_mut().push(app_state()));
    for now in [
        AppState::Inactive,
        AppState::Inactive,
        AppState::Hidden,
        AppState::Active,
    ] {
        environment::set_app_state(&mut scene, now);
    }
    assert_eq!(
        *heard.borrow(),
        [
            AppState::Active,
            AppState::Inactive,
            AppState::Hidden,
            AppState::Active
        ]
    );
}

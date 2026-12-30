use std::rc::Rc;

use aratu_scene::Scene;

use super::{BLUE, GREEN, RED, quad_at};
use crate::host::{access, environment, flush, mounting};
use crate::{
    AppState, Appearance, Element, Headless, Insets, Signal, app_state, appearance, column,
    display_scale, light_dark, mount, row, safe_area, set_appearance, signal, system_bars, text,
    text_area, text_scale,
};

#[test]
fn colors_follow_the_appearance_from_the_first_frame() {
    let mut scene = Scene::new();
    environment::set_appearance(Appearance::Dark);
    let root = column()
        .fill()
        .background(light_dark(GREEN, BLUE))
        .border(2.0, light_dark(RED, GREEN));
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let style = quad_at(&scene, 50.0, 50.0).1;
    assert_eq!((style.fill, style.border_color), (BLUE, GREEN));

    environment::set_appearance(Appearance::Light);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let style = quad_at(&scene, 50.0, 50.0).1;
    assert_eq!((style.fill, style.border_color), (GREEN, RED));
}

#[test]
fn an_app_is_light_or_dark_as_it_chose_or_as_the_system_is() {
    let mut app = Headless::new(100.0, 100.0, 1.0, || {
        text(move || format!("{:?}", appearance()))
    });
    let mut look = |system, choice| {
        app.set_appearance(system);
        set_appearance(choice);
        app.settle();
        app.read().concat()
    };
    assert_eq!(look(Appearance::Dark, None), "Dark");
    assert_eq!(look(Appearance::Dark, Some(Appearance::Light)), "Light");
    assert_eq!(look(Appearance::Light, Some(Appearance::Light)), "Light");
    assert_eq!(look(Appearance::Light, Some(Appearance::Dark)), "Dark");
    assert_eq!(look(Appearance::Light, None), "Light");
    set_appearance(Some(Appearance::Dark));
    let app = Headless::new(100.0, 100.0, 1.0, || text(format!("{:?}", appearance())));
    assert_eq!(app.read(), ["Light"], "another app chose nothing yet");
}

#[test]
fn an_app_without_a_window_has_the_bars_that_it_is_given() {
    let page = || {
        let top = row().height(10.0).background(RED);
        column().fill().padding_edges(safe_area).child(top)
    };
    let bars = Insets {
        top: 59.0,
        bottom: 34.0,
        ..Insets::default()
    };
    let mut app = Headless::new(100.0, 200.0, 1.0, page);
    let top = |app: &Headless| {
        let mut rows = (0..200).map(|y| app.scene().hit_test(50.0, y as f32 + 0.5));
        rows.position(|hit| hit.is_some())
    };
    assert_eq!(top(&app), Some(0));
    app.set_safe_area(bars);
    assert_eq!((top(&app), system_bars()), (Some(59), bars));
    let next = Headless::new(100.0, 200.0, 1.0, page);
    assert_eq!((top(&next), system_bars()), (Some(0), Insets::default()));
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
    let title = text("Crab").font_size(20.0).line_height(25.0);
    let root = column().child(title).child(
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
    let states = Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = Rc::clone(&states);
    let _watch = aratu_reactive::effect(move || log.borrow_mut().push(app_state()));
    for now in [
        AppState::Active,
        AppState::Active,
        AppState::Inactive,
        AppState::Hidden,
    ] {
        environment::set_app_state(&mut scene, now);
    }
    assert_eq!(
        *states.borrow(),
        [
            AppState::Inactive,
            AppState::Active,
            AppState::Inactive,
            AppState::Hidden
        ]
    );
}

fn hairline(told: Signal<Vec<f32>>) -> Element {
    let thickness = move || {
        let scale = display_scale();
        told.update(|told| told.push(scale));
        1.0 / scale
    };
    column().fill().child(row().height(thickness))
}

#[test]
fn an_app_is_told_how_many_pixels_a_point_has() {
    let told = signal(Vec::new());
    let app = Headless::new(100.0, 100.0, 3.0, move || hairline(told));
    assert_eq!(told.get(), [3.0], "from the start");
    drop(app);
}

#[test]
fn what_was_mounted_before_does_not_follow_the_display_of_the_next() {
    let (one, next) = (signal(Vec::new()), signal(Vec::new()));
    let mut scene = Scene::new();
    mount(&mut scene, hairline(one), 200.0, 200.0, 1.0);
    let mut scene = Scene::new();
    mount(&mut scene, hairline(next), 200.0, 200.0, 2.0);
    assert_eq!((one.get(), next.get()), (vec![1.0], vec![2.0]));
}

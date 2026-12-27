//! A page that only gets taller or lower, as beside a keyboard.

use aratu_scene::Scene;
use aratu_shell::Insets;

use crate::host::{environment, flush, mounting, testing};
use crate::{
    Element, Headless, Rgba, Signal, column, list, mount, row, safe_area, scroll, signal, text,
    text_input,
};

const GREEN: Rgba = Rgba::rgb(0, 160, 0);

fn line(at: usize) -> Element {
    let words = text(format!("Line {at}")).font_size(10.0);
    row().height(20.0).background(GREEN).child(words)
}

fn page(lines: usize, position: Signal<f64>) -> Element {
    let lines = scroll()
        .flex(1.0)
        .position(position)
        .children((0..lines).map(line));
    let bar = row().height(30.0).background(Rgba::BLACK);
    column()
        .fill()
        .padding_edges(safe_area)
        .child(lines)
        .child(bar)
}

// How many elements a step of the keyboard places at most, and for how many it finds the end of the
// content.
fn steps_of_the_keyboard(lines: usize) -> [usize; 2] {
    mounting::reset();
    environment::set_safe_area(Insets::default());
    let mut scene = Scene::new();
    mount(&mut scene, page(lines, signal(0.0)), 200.0, 400.0, 2.0);
    let before = testing::ends_found();
    let steps = [10.0, 60.0, 200.0, 20.0].map(|bottom| {
        environment::set_safe_area(Insets::bottom(bottom));
        flush::flush(&mut scene, 200.0, 400.0, 2.0)
    });
    environment::set_safe_area(Insets::default());
    let placed = steps.into_iter().max().unwrap_or_default();
    [placed, testing::ends_found() - before]
}

#[test]
fn a_step_of_the_keyboard_places_nothing_that_scrolls() {
    let [few, many] = [3, 300].map(|lines| steps_of_the_keyboard(lines)[0]);
    assert_eq!(few, many);
    assert!(few <= 4, "{few}: the page, what scrolls and the bar");
}

#[test]
fn the_end_of_a_page_is_not_looked_for_in_each_step_of_the_keyboard() {
    assert_eq!(steps_of_the_keyboard(30)[1], 0);
}

#[test]
fn a_page_scrolls_to_its_end_whatever_its_height() {
    let position = signal(0.0);
    let mut app = Headless::new(200.0, 400.0, 1.0, move || page(30, position));
    let mut end_at = |height: f32| {
        app.set_size(200.0, height);
        position.set(f64::INFINITY);
        app.settle();
        let last = app.find("Line 29").expect("the last line is in sight");
        (
            position.get(),
            last.frame[1] + last.frame[3] <= height - 30.0,
        )
    };
    for (height, end) in [(400.0, 230.0), (300.0, 330.0), (800.0, 0.0), (500.0, 130.0)] {
        assert_eq!(end_at(height), (end, true), "{height}");
    }
}

#[test]
fn a_line_that_comes_with_the_keyboard_lengthens_the_page() {
    let (position, lines) = (signal(0.0), signal(20));
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        let all = column().each(
            move || (0..lines.get()).collect::<Vec<usize>>(),
            |at| *at,
            |at| line(at.get_untracked()),
        );
        let page = scroll().flex(1.0).position(position).child(all);
        column().fill().padding_edges(safe_area).child(page)
    });
    for (height, count, end) in [(100.0, 20, 100.0), (150.0, 25, 250.0), (200.0, 25, 300.0)] {
        lines.set(count);
        app.set_safe_area(Insets::bottom(height));
        position.set(f64::INFINITY);
        app.settle();
        assert_eq!(position.get(), end, "{count} lines over {height}");
    }
}

#[test]
fn rows_come_into_a_list_that_gets_taller() {
    let mut app = Headless::new(200.0, 100.0, 1.0, || {
        column()
            .fill()
            .child(list(50, 20.0, |at| line(at.get_untracked())).flex(1.0))
    });
    assert!(app.find("Line 14").is_none());
    app.set_size(200.0, 300.0);
    app.settle();
    let last = app.find("Line 14").expect("the row is mounted");
    assert_eq!(last.frame[1], 280.0);
}

#[test]
fn the_next_field_is_looked_for_only_around_fields() {
    let looked_at = [3, 300].map(|lines| {
        let is_written_in = signal(false);
        let mut app = Headless::new(200.0, 400.0, 1.0, move || {
            let field = |name: &str| text_input(signal(name.to_owned())).height(30.0);
            let first = field("title").focused(is_written_in);
            let page = page(lines, signal(0.0));
            column()
                .fill()
                .child(first)
                .child(page)
                .child(field("author"))
        });
        let before = testing::looked_at_for_fields();
        is_written_in.set(true);
        app.settle();
        testing::looked_at_for_fields() - before
    });
    assert_eq!(looked_at[0], looked_at[1]);
    assert!(looked_at[0] > 0);
}

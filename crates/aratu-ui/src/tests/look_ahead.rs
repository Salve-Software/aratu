//! What a backend draws ahead of time is there before it comes in sight, and not in the first frame.

use aratu_scene::{Image, Scene};

use crate::host::{flush, look_ahead, mounting, testing};
use crate::{
    Element, Headless, Signal, column, effect, horizontal_scroll, image, measured_list, row,
    scroll, show, signal, text,
};

const FRAME: f64 = 1.0 / 120.0;
const ROW: f64 = 20.0;
const VIEW: f32 = 200.0;
const AHEAD: f32 = 200.0;

fn rows_of_text(position: Signal<f64>) -> Element {
    let row_of = |index: Signal<usize>| {
        row()
            .height(ROW as f32)
            .child(text(move || format!("Row {}", index.get())))
    };
    measured_list(1_000, ROW as f32, row_of)
        .position(position)
        .fill()
}

fn span_of_rows() -> (usize, usize) {
    let mounted = testing::mounted_rows();
    let ends = (mounted.iter().min(), mounted.iter().max());
    (*ends.0.expect("a row"), *ends.1.expect("a row") + 1)
}

fn letters(app: &Headless) -> usize {
    let layers = app.scene().layers().iter();
    layers
        .map(|layer| {
            layer
                .glyphs
                .rects()
                .iter()
                .filter(|rect| rect.w > 0.0)
                .count()
        })
        .sum()
}

#[test]
fn rows_past_the_window_come_a_few_in_each_frame_after_the_first() {
    let position = signal(0.0);
    let mut app = Headless::new(100.0, VIEW, 2.0, move || rows_of_text(position));
    assert_eq!(span_of_rows(), (0, 12), "ten in sight, and two");
    app.set_drawn_ahead([0.0, AHEAD]);
    let mut spans = vec![span_of_rows().1];
    while spans.last() != Some(&20) {
        app.advance(FRAME);
        spans.push(span_of_rows().1);
        assert!(spans.len() < 9, "{spans:?}");
    }
    let most_in_a_frame = spans.windows(2).map(|pair| pair[1] - pair[0]).max();
    assert!(most_in_a_frame <= Some(4), "{spans:?}");
    app.settle();
    assert_eq!(span_of_rows(), (0, 20), "as far as is drawn, and no more");
}

#[test]
fn the_first_frame_has_only_the_rows_near_sight() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, rows_of_text(signal(0.0)));
    for until in [12, 16, 20] {
        look_ahead::set_distance([0.0, AHEAD]);
        flush::flush(&mut scene, 100.0, VIEW, 2.0);
        assert_eq!(span_of_rows(), (0, until));
        assert_eq!(testing::is_behind(), until < 20);
    }
}

#[test]
fn a_new_version_of_the_app_has_them_too() {
    let list = || rows_of_text(signal(0.0));
    let mut app = Headless::new(100.0, VIEW, 2.0, list);
    app.set_drawn_ahead([0.0, AHEAD]);
    app.settle();
    app.reload(list);
    app.settle();
    assert_eq!(span_of_rows(), (0, 20));
}

#[test]
fn rows_taller_than_was_thought_come_a_few_in_each_frame_too() {
    let row_of = |_| row().height(ROW as f32);
    let list = move || measured_list(1_000, 5.0, row_of).fill();
    let mut app = Headless::new(100.0, VIEW, 2.0, list);
    let mut before = testing::mounted_rows().len();
    app.set_drawn_ahead([0.0, AHEAD]);
    for _ in 0..20 {
        let count = testing::mounted_rows().len();
        assert!(count <= before + 4, "{count} rows after {before}");
        before = count;
        app.advance(FRAME);
    }
    assert!(!testing::is_behind());
}

#[test]
fn a_list_that_scrolls_has_the_rows_and_letters_of_what_is_drawn_ahead() {
    let position = signal(4_000.0);
    let mut app = Headless::new(100.0, VIEW, 2.0, move || rows_of_text(position));
    app.set_drawn_ahead([0.0, AHEAD]);
    app.settle();
    let first = (position.get() / ROW) as usize;
    let (from, until) = span_of_rows();
    assert!(
        from <= first - 10 && first + 20 <= until,
        "{from} to {until}"
    );
    let at_rest = letters(&app);
    for step in 1..=60 {
        position.set(4_000.0 + 15.0 * f64::from(step));
        app.advance(FRAME);
        let top = (position.get() / ROW).floor() as usize;
        let mounted = testing::mounted_rows();
        let is_there = |row: usize| mounted.contains(&row);
        assert!(
            (top - 9..top + 19).all(is_there),
            "at step {step}: {mounted:?}"
        );
    }
    assert!(
        letters(&app) * 10 >= at_rest * 9,
        "{} for {at_rest}",
        letters(&app)
    );
}

#[test]
fn a_page_has_the_letters_past_the_window_from_its_second_frame_on() {
    let lines = || (0..100).map(|at| text(format!("Line {at}")).height(20.0));
    let page = move || scroll().fill().child(column().children(lines()));
    let mut app = Headless::new(100.0, VIEW, 2.0, page);
    let in_sight = letters(&app);
    app.set_drawn_ahead([0.0, AHEAD]);
    app.settle();
    let ahead = letters(&app);
    assert!(ahead > in_sight * 3 / 2, "{ahead} letters, from {in_sight}");
}

#[test]
fn a_page_that_opens_waits_with_what_is_past_the_window() {
    let is_open = signal(false);
    let position = signal(0.0);
    let list = move || rows_of_text(position).fill();
    let page = move || {
        column()
            .fill()
            .child(show(move || is_open.get(), list).fill())
    };
    let mut app = Headless::new(100.0, VIEW, 2.0, page);
    app.set_drawn_ahead([0.0, AHEAD]);
    app.settle();
    is_open.set(true);
    app.advance(FRAME);
    assert_eq!(
        span_of_rows(),
        (0, 12),
        "the frame that opens it has enough to do"
    );
    assert!(testing::is_behind(), "and another is asked for");
    app.settle();
    assert_eq!(span_of_rows(), (0, 20));
}

#[test]
fn a_scroll_view_in_a_row_does_not_make_the_list_wait() {
    let position = signal(4_000.0);
    let shelf = || horizontal_scroll().child(row().size(300.0, 10.0));
    let row_of = move |index: Signal<usize>| {
        let name = text(move || format!("Row {}", index.get()));
        row().height(ROW as f32).child(name).child(shelf())
    };
    let list = move || {
        let list = measured_list(1_000, ROW as f32, row_of).kinds(|index| index as u64);
        list.position(position).fill()
    };
    let mut app = Headless::new(100.0, VIEW, 2.0, list);
    app.set_drawn_ahead([0.0, AHEAD]);
    app.settle();
    let at_rest = letters(&app);
    for step in 1..=60 {
        position.set(4_000.0 + 25.0 * f64::from(step));
        app.advance(FRAME);
        let now = letters(&app);
        assert!(
            now * 10 >= at_rest * 9,
            "at step {step}: {now} of {at_rest}"
        );
    }
}

#[test]
fn rows_ahead_are_built_for_their_own_kind() {
    let is_header = |index: usize| index.is_multiple_of(7);
    let (position, builds) = (signal(0.0), signal(0));
    let row_of = move |index: Signal<usize>| {
        builds.update(|count| *count += 1);
        let kind = is_header(index.get_untracked());
        effect(move || assert_eq!(is_header(index.get()), kind));
        row().height(ROW as f32)
    };
    let list = move || {
        let list = measured_list(10_000, ROW as f32, row_of).kinds(is_header);
        list.position(position).fill()
    };
    let mut app = Headless::new(100.0, VIEW, 2.0, list);
    app.set_drawn_ahead([0.0, AHEAD]);
    app.settle();
    for step in 1..=400 {
        position.set(9.0 * f64::from(step));
        app.advance(FRAME);
        let last_in_reach = ((position.get() + f64::from(VIEW + AHEAD)) / ROW) as usize;
        assert!(
            testing::mounted_rows().contains(&(last_in_reach - 1)),
            "{step}"
        );
    }
    assert!(builds.get() <= 48, "{} rows were built", builds.get());
}

#[test]
fn images_are_shown_little_farther_than_is_drawn() {
    let dot = || Image::new(1, 1, vec![255; 4]).expect("a valid size");
    let at = move |top: f32| image(dot()).size(10.0, 10.0).absolute().top(top);
    let content = move || {
        let content = column().height(3_000.0).shrink(0.0);
        content
            .child(at(VIEW + 0.9 * AHEAD))
            .child(at(VIEW + 1.7 * AHEAD))
    };
    let mut app = Headless::new(100.0, VIEW, 2.0, move || scroll().fill().child(content()));
    let shown = |app: &Headless| -> usize {
        let layers = app.scene().layers().iter();
        layers
            .map(|layer| {
                layer
                    .pictures
                    .rects()
                    .iter()
                    .filter(|rect| rect.w > 0.0)
                    .count()
            })
            .sum()
    };
    assert_eq!(shown(&app), 0);
    app.set_drawn_ahead([0.0, AHEAD]);
    app.settle();
    assert_eq!(shown(&app), 1);
}

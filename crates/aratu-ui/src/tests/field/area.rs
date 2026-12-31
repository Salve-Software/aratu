use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::Key;

use super::{
    COMMAND, SHIFT, area, boxed, cursor, drawn, field, glyphs, marks, open, press, pressed, typed,
    with,
};
use crate::host::wishes::wishes;
use crate::host::{environment, flush, testing, text_input};
use crate::{Element, Headless, column, mount, row, scroll, signal, text};

#[test]
fn an_area_wraps_its_text_and_grows_with_it() {
    let value = signal(String::from("one"));
    let mut scene = open(column().fill().child(area(value)));
    assert_eq!(boxed(&scene).h, 36.0, "a row and the padding");

    value.set("one two three four five".into());
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    let rows = (boxed(&scene).h - 16.0) / 20.0;
    assert!((2.0..=3.0).contains(&rows), "{rows} rows");

    value.set("a\nb\n\nc\n".into());
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(boxed(&scene).h, 116.0, "five rows, two of them empty");
}

#[test]
fn enter_breaks_the_line_of_an_area_and_command_submits() {
    let sent = Rc::new(RefCell::new(Vec::new()));
    let value = signal(String::from("ab"));
    let sink = Rc::clone(&sent);
    let area = area(value).on_submit(move |text| sink.borrow_mut().push(text.to_owned()));
    let mut scene = open(column().fill().child(area));
    press(&mut scene, 60.0, 18.0);

    pressed(&mut scene, Key::Enter);
    typed(&mut scene, "c\r\nd");
    assert_eq!(value.get(), "ab\nc\nd");
    assert!(sent.borrow().is_empty());

    with(&mut scene, Key::Enter, COMMAND);
    assert_eq!(*sent.borrow(), ["ab\nc\nd"]);
    assert_eq!(value.get(), "ab\nc\nd");
}

#[test]
fn a_line_break_put_in_a_field_of_one_line_is_a_blank() {
    let value = signal(String::new());
    let mut scene = open(field(value));
    press(&mut scene, 100.0, 35.0);
    typed(&mut scene, "a\r\nb\nc");
    assert_eq!(value.get(), "a b c");
}

#[test]
fn the_caret_goes_up_and_down_keeping_its_way_across() {
    let value = signal(String::from("wide line\nii\nanother one"));
    let mut scene = open(column().fill().child(area(value).width(300.0)));
    press(&mut scene, 290.0, 60.0);
    assert_eq!(cursor(), 24, "at the end");
    pressed(&mut scene, Key::Left);
    pressed(&mut scene, Key::Left);
    let (start, _) = marks(&scene);

    pressed(&mut scene, Key::Up);
    assert_eq!(cursor(), 12, "the short line ends before");
    pressed(&mut scene, Key::Up);
    let (caret, _) = marks(&scene);
    assert!((caret.x - start.x).abs() < 9.0, "{caret:?} above {start:?}");
    pressed(&mut scene, Key::Down);
    pressed(&mut scene, Key::Down);
    assert_eq!(cursor(), 22, "back to where it was");

    pressed(&mut scene, Key::Down);
    assert_eq!(cursor(), 24, "past the last row is the end");
    for _ in 0..3 {
        pressed(&mut scene, Key::Up);
    }
    assert_eq!(cursor(), 0, "and past the first, the start");
}

#[test]
fn home_and_end_stay_in_the_row_and_command_goes_all_the_way() {
    let value = signal(String::from("one\ntwo three four five six\nseven"));
    let mut scene = open(column().fill().child(area(value)));
    press(&mut scene, 20.0, 38.0);
    let row_start = 4;

    pressed(&mut scene, Key::End);
    let row_end = cursor();
    assert!(
        (8..27).contains(&row_end),
        "{row_end} is where the row broke"
    );
    let (caret, _) = marks(&scene);
    assert_eq!(caret.y, 28.0, "still on the second row");
    pressed(&mut scene, Key::Home);
    assert_eq!(cursor(), row_start);
    with(&mut scene, Key::Right, COMMAND);
    assert_eq!(cursor(), row_end);
    with(&mut scene, Key::Up, COMMAND);
    assert_eq!(cursor(), 0);
    with(&mut scene, Key::Down, COMMAND);
    assert_eq!(cursor(), value.get().len());
}

#[test]
fn a_word_too_long_for_a_row_ends_it_on_that_row() {
    let value = signal("w".repeat(20));
    let mut scene = open(column().fill().child(area(value)));
    press(&mut scene, 10.0, 18.0);

    pressed(&mut scene, Key::End);
    let (caret, _) = marks(&scene);
    assert_eq!(
        caret.y, 8.0,
        "on the first row, though the next starts there"
    );
    pressed(&mut scene, Key::Right);
    let (caret, _) = marks(&scene);
    assert_eq!(caret.y, 28.0);
}

#[test]
fn a_selection_over_many_rows_takes_three_rectangles_at_most() {
    let value = signal(["some words"; 8].join("\n"));
    let mut scene = open(column().fill().child(area(value).width(200.0)));
    press(&mut scene, 40.0, 18.0);

    for _ in 0..6 {
        with(&mut scene, Key::Down, SHIFT);
    }
    let selected = drawn(&scene, 64);
    assert_eq!(selected.len(), 3, "{selected:?}");
    let [first, block, last] = [selected[0], selected[1], selected[2]];
    assert_eq!((first.h, block.h, last.h), (20.0, 100.0, 20.0));
    assert!(first.x > block.x && last.w < block.w);
    assert_eq!(marks(&scene).0, Rect::default(), "no caret");

    typed(&mut scene, "-");
    assert_eq!(drawn(&scene, 64), []);
    assert!(value.get().len() < 30, "{:?}", value.get());
}

#[test]
fn a_mouse_selects_by_dragging_and_words_and_lines_by_pressing_again() {
    let value = signal(String::from("one two three"));
    let mut scene = open(field(value));
    let shown = glyphs(&scene);
    let at = |glyph: usize| shown[glyph].0.x + 0.5;
    let state = || text_input::text_input().expect("a focused field").state;
    let mouse = |scene: &mut Scene, from: f32, to: f32, now: f64| {
        assert!(testing::pointer_down(scene, from, 35.0, false, now));
        testing::pointer_move(to, 35.0, now + 0.05);
        flush::flush(scene, 400.0, 200.0, 1.0);
        testing::pointer_up(scene, to, 35.0, now + 0.1);
    };

    mouse(&mut scene, at(0), at(6), 0.0);
    assert_eq!((state().anchor, state().cursor), (0, 8), "one and two");
    mouse(&mut scene, at(4), at(4), 5.0);
    mouse(&mut scene, at(4), at(4), 5.2);
    assert_eq!((state().anchor, state().cursor), (4, 7), "a word");
    mouse(&mut scene, at(4), at(4), 5.4);
    assert_eq!((state().anchor, state().cursor), (0, 13), "the line");
    mouse(&mut scene, at(4), at(4), 9.0);
    assert_eq!((state().anchor, state().cursor), (5, 5), "much later");
}

#[test]
fn a_finger_that_scrolls_from_a_field_does_not_focus_it() {
    let value = signal(String::from("text"));
    let rows = (0..10).map(|_| row().height(60.0).shrink(0.0).background(Rgba::BLACK));
    let mut scene = open(
        scroll()
            .fill()
            .child(area(value).width(300.0))
            .children(rows),
    );

    testing::pointer_down(&mut scene, 100.0, 20.0, true, 0.0);
    testing::pointer_move(100.0, -40.0, 0.05);
    testing::pointer_up(&scene, 100.0, -40.0, 0.1);

    assert!(text_input::text_input().is_none());
}

#[test]
fn a_tap_on_something_with_a_tap_of_its_own_leaves_the_field_focused() {
    let (value, sent) = (signal(String::from("text")), signal(0));
    let send = row()
        .size(80.0, 40.0)
        .on_tap(move || sent.update(|sent| *sent += 1));
    let rest = row().size(80.0, 40.0).background(Rgba::BLACK);
    let page = column().fill().child(area(value)).child(send).child(rest);
    let mut scene = open(page);
    press(&mut scene, 60.0, 18.0);

    press(&mut scene, 20.0, 56.0);
    assert_eq!(sent.get(), 1);
    assert!(text_input::text_input().is_some(), "to go on writing");
    press(&mut scene, 20.0, 96.0);
    assert!(text_input::text_input().is_none());
}

#[test]
fn text_wider_than_its_field_follows_the_caret_inside_it() {
    let value = signal(String::new());
    let mut scene = open(field(value));
    press(&mut scene, 100.0, 35.0);
    typed(&mut scene, &"wide words ".repeat(8));

    let [x, _, width, _] = wishes().caret.expect("a caret");
    let [left, _, wide, _] = text_input::text_input().expect("a focused field").frame;
    assert!(
        x + width <= left + wide + 0.5 && x > left + wide - 12.0,
        "{x} at the end"
    );
    assert_eq!(boxed(&scene).h, 36.0, "on one row");

    pressed(&mut scene, Key::Home);
    let [x, ..] = wishes().caret.expect("a caret");
    assert_eq!(x, left, "and back to the start");
}

#[test]
fn an_area_with_a_limit_scrolls_inside_it() {
    let value = signal(String::new());
    let limited = area(value).max_lines(3).min_lines(2);
    let mut scene = open(column().fill().child(limited));
    assert_eq!(boxed(&scene).h, 56.0, "two rows from the start");
    press(&mut scene, 60.0, 18.0);

    typed(&mut scene, "1\n2\n3\n4\n5\n6");
    assert_eq!(boxed(&scene).h, 76.0, "three rows at most");
    let [_, y, _, height] = wishes().caret.expect("a caret");
    assert!(y >= 8.0 && y + height <= 68.5, "{y} is in sight");
    with(&mut scene, Key::Up, COMMAND);
    let [_, y, ..] = wishes().caret.expect("a caret");
    assert_eq!(y, 8.0);
}

#[test]
fn a_long_text_leaves_room_over_the_keyboard() {
    let mut app = Headless::new(400.0, 200.0, 1.0, || {
        let text = signal("1\n2\n3\n4\n5\n6\n7\n8".to_owned());
        let field = area(text).max_lines(8).accessibility_label("Message");
        column().fill().child(field)
    });
    let mut rows_over = |keyboard| {
        app.set_safe_area(crate::Insets::bottom(keyboard));
        app.settle();
        let [.., height] = app.find("Message").expect("the field").frame;
        (height - 16.0) / 20.0
    };
    assert_eq!(rows_over(0.0), 6.0, "three fifths of the window");
    assert_eq!(rows_over(100.0), 3.0, "and of what the keyboard leaves");
    assert_eq!(rows_over(190.0), 1.0, "there is always one");
    assert_eq!(rows_over(0.0), 6.0);
}

#[test]
fn the_line_that_is_written_stays_in_sight_as_its_letters_grow() {
    let limited = area(signal(String::new())).max_lines(3);
    let mut scene = open(column().fill().child(limited));
    press(&mut scene, 60.0, 18.0);
    typed(&mut scene, "1\n2\n3\n4\n5\n6");
    environment::set_text_scale(2.0);
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    let rows = boxed(&scene).h - 16.0;
    let [_, y, _, height] = wishes().caret.expect("a caret");
    assert_eq!([y, height], [8.0 + rows * 2.0 / 3.0, rows / 3.0]);
    environment::set_text_scale(1.0);
}

#[test]
fn the_screen_scrolls_to_a_caret_the_keyboard_would_cover() {
    let (value, covered) = (signal(String::new()), signal(0.0));
    let rows = (0..3).map(|_| row().height(50.0).shrink(0.0).background(Rgba::BLACK));
    let page = scroll().fill().children(rows).child(area(value));
    let mut scene = open(
        page.child(row().height(300.0).shrink(0.0))
            .position(covered),
    );
    press(&mut scene, 60.0, 168.0);
    let [_, y, ..] = wishes().caret.expect("a caret");
    assert_eq!(y, 158.0, "in sight where it is");

    environment::set_safe_area(crate::Insets {
        bottom: 90.0,
        ..crate::Insets::default()
    });
    flush::flush(&mut scene, 400.0, 200.0, 1.0);

    let [_, y, _, height] = wishes().caret.expect("a caret");
    assert!(y + height <= 110.0, "{y} is over the keyboard");
    assert!(y + height > 90.0, "{y} is no further than the field takes");
    environment::set_safe_area(crate::Insets::default());
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-ui time_typing -- --ignored --nocapture"]
fn time_typing_in_a_long_text() {
    for paragraphs in [2, 20, 200, 2_000] {
        let paragraph = "The aratu is a crab of the mangroves, and it climbs. ".repeat(9);
        let value = signal(vec![paragraph.as_str(); paragraphs].join("\n"));
        let started = std::time::Instant::now();
        let mut scene = Scene::new();
        let page = scroll().fill().child(area(value).width(360.0));
        mount(&mut scene, page, 400.0, 800.0, 3.0);
        let first = started.elapsed();
        testing::press(&mut scene, 100.0, 300.0);
        let mut times = Vec::new();
        for _ in 0..40 {
            for layer in scene.layers_mut() {
                layer.quads.flush_rects(|_, _| {});
                layer.glyphs.flush_rects(|_, _| {});
                layer.glyphs.flush_styles(|_, _| {});
            }
            let started = std::time::Instant::now();
            text_input::type_text("a");
            flush::flush(&mut scene, 400.0, 800.0, 3.0);
            times.push(started.elapsed());
        }
        times.sort();
        let glyphs: usize = scene.layers().iter().map(|layer| layer.glyphs.len()).sum();
        println!(
            "{} characters, {glyphs} glyphs in the scene: mounted in {first:?}, a key {:?} (up to {:?})",
            value.get().len(),
            times[times.len() / 2],
            times[times.len() - 1],
        );
    }
}

#[test]
fn a_text_area_that_only_grows_has_no_scroll_element_of_its_own() {
    let layers = |area: Element| {
        let page = scroll().fill().child(area).child(text("Below"));
        open(page).order().len()
    };
    let grows = layers(area(signal(String::new())));
    assert_eq!(grows, layers(text("Above")), "no layer more than a text");
    assert!(layers(area(signal(String::new())).max_lines(3)) > grows);
}

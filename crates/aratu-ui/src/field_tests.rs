use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::{EditState, Key, Modifiers};

use crate::host::{access, gestures, mounting, placing, surroundings, testing, writing};
use crate::{
    Element, Signal, batch, column, mount, row, scroll, show, signal, text, text_area, text_input,
};

const INK: Rgba = Rgba::rgb(20, 20, 20);

fn field(value: Signal<String>) -> Element {
    column().fill().padding(20.0).child(
        text_input(value)
            .placeholder("Search")
            .font_size(16.0)
            .color(INK)
            .padding(8.0)
            .width(200.0)
            .background(Rgba::WHITE),
    )
}

fn glyphs(scene: &Scene) -> Vec<(Rect, Rgba)> {
    let mut shown = Vec::new();
    for layer in scene.order() {
        let store = &scene[*layer].glyphs;
        for (rect, style) in store.rects().iter().zip(store.styles()) {
            if rect.w > 0.0 {
                shown.push((*rect, style.color));
            }
        }
    }
    shown.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    shown
}

/// The quads in the ink, or in its faint shade, over the text of the field.
fn drawn(scene: &Scene, alpha: u8) -> Vec<Rect> {
    let layers = scene.order().iter().map(|layer| &scene[*layer]);
    let text = layers.filter(|layer| !layer.glyphs.is_empty());
    let quads = text.flat_map(|layer| layer.quads.rects().iter().zip(layer.quads.styles()));
    let Rgba([red, green, blue, _]) = INK;
    let mut drawn: Vec<Rect> = quads
        .filter(|(rect, style)| rect.w > 0.0 && style.fill == Rgba::new(red, green, blue, alpha))
        .map(|(rect, _)| *rect)
        .collect();
    drawn.sort_by(|a, b| a.y.total_cmp(&b.y));
    drawn
}

/// The caret and the first rectangle of the selection.
fn marks(scene: &Scene) -> (Rect, Rect) {
    let caret = drawn(scene, 255).into_iter().find(|rect| rect.h > 1.0);
    let selection = drawn(scene, 64).first().copied();
    (caret.unwrap_or_default(), selection.unwrap_or_default())
}

fn press(scene: &mut Scene, x: f32, y: f32) {
    testing::press(scene, x, y);
    placing::flush(scene, 400.0, 200.0, 1.0);
}

fn typed(scene: &mut Scene, text: &str) {
    writing::type_text(text);
    placing::flush(scene, 400.0, 200.0, 1.0);
}

fn pressed(scene: &mut Scene, key: Key) {
    writing::key(key, Modifiers::default());
    placing::flush(scene, 400.0, 200.0, 1.0);
}

#[test]
fn typing_into_a_focused_field_writes_its_value() {
    let mut scene = Scene::new();
    let value = signal(String::new());
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);

    press(&mut scene, 100.0, 35.0);
    typed(&mut scene, "crab");

    assert_eq!(value.get(), "crab");
    let shown = glyphs(&scene);
    assert_eq!(shown.len(), 4);
    assert!(shown.iter().all(|(_, color)| *color == INK));
    assert!(shown[0].0.x >= 28.0, "inside the padding: {:?}", shown[0].0);
}

#[test]
fn a_field_shows_its_placeholder_faintly_while_empty() {
    let mut scene = Scene::new();
    let value = signal(String::new());
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);

    let shown = glyphs(&scene);

    assert_eq!(shown.len(), 6, "Search");
    assert!(
        shown
            .iter()
            .all(|(_, color)| color.0[3] < 255 && color.0[3] > 0)
    );
    assert_eq!(value.get(), "", "the placeholder is not the value");
}

#[test]
fn keys_edit_at_the_cursor() {
    let mut scene = Scene::new();
    let value = signal(String::from("hello"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 210.0, 35.0);

    pressed(&mut scene, Key::Backspace);
    pressed(&mut scene, Key::Left);
    pressed(&mut scene, Key::Left);
    typed(&mut scene, "X");

    assert_eq!(value.get(), "heXll");
    pressed(&mut scene, Key::End);
    typed(&mut scene, "!");
    assert_eq!(value.get(), "heXll!");
}

#[test]
fn a_press_puts_the_cursor_between_the_glyphs_under_it() {
    let mut scene = Scene::new();
    let value = signal(String::from("abcdef"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    let shown = glyphs(&scene);
    let between = (shown[2].0.x + shown[2].0.w + shown[3].0.x) / 2.0;

    press(&mut scene, between, 35.0);
    typed(&mut scene, "-");

    assert_eq!(value.get(), "abc-def");
}

#[test]
fn a_value_set_from_outside_shows_and_puts_the_cursor_at_its_end() {
    let mut scene = Scene::new();
    let value = signal(String::from("old"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 30.0, 35.0);

    value.set(String::from("new"));
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    typed(&mut scene, "s");

    assert_eq!(value.get(), "news");
    assert_eq!(glyphs(&scene).len(), 4);
}

#[test]
fn enter_calls_on_submit_with_the_text() {
    let mut scene = Scene::new();
    let value = signal(String::from("query"));
    let sent = Rc::new(RefCell::new(Vec::new()));
    let root =
        column()
            .fill()
            .padding(20.0)
            .child(text_input(value).padding(8.0).width(200.0).on_submit({
                let sent = Rc::clone(&sent);
                move |text| sent.borrow_mut().push(text.to_owned())
            }));
    mount(&mut scene, root, 400.0, 200.0, 1.0);
    press(&mut scene, 100.0, 35.0);

    pressed(&mut scene, Key::Enter);

    assert_eq!(*sent.borrow(), ["query"]);
}

#[test]
fn a_press_elsewhere_takes_the_focus_away() {
    let mut scene = Scene::new();
    let value = signal(String::new());
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 100.0, 35.0);

    press(&mut scene, 380.0, 180.0);
    typed(&mut scene, "lost");

    assert_eq!(value.get(), "");
    assert_eq!(marks(&scene).0, Rect::default(), "no caret");
}

#[test]
fn the_caret_stands_after_the_text_and_blinks() {
    let mut scene = Scene::new();
    let value = signal(String::from("ab"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 210.0, 35.0);

    let (caret, _) = marks(&scene);
    let shown = glyphs(&scene);
    let end = shown[1].0.x + shown[1].0.w;
    let (area, blink) = writing::caret();

    assert!(caret.w > 0.0 && caret.h >= 16.0, "{caret:?}");
    assert!((caret.x - end).abs() <= 2.5, "{caret:?} after {end}");
    assert!(area.is_some(), "the shell is told where it is");
    assert!(blink.is_some(), "and when to show it next");
}

#[test]
fn select_all_paints_the_selection_and_hides_the_caret() {
    let mut scene = Scene::new();
    let value = signal(String::from("hello"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 210.0, 35.0);

    let command = Modifiers {
        command: true,
        ..Modifiers::default()
    };
    writing::key(Key::Character('a'), command);
    placing::flush(&mut scene, 400.0, 200.0, 1.0);

    let (caret, selection) = marks(&scene);
    let shown = glyphs(&scene);
    assert_eq!(caret, Rect::default());
    assert!(selection.x <= shown[0].0.x + 0.5);
    assert!(selection.x + selection.w >= shown[4].0.x + shown[4].0.w - 0.5);
    typed(&mut scene, "bye");
    assert_eq!(value.get(), "bye", "typing replaces the selection");
}

#[test]
fn a_composition_shows_at_the_cursor_until_it_commits() {
    let mut scene = Scene::new();
    let value = signal(String::from("ab"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 210.0, 35.0);

    writing::compose("ka");
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(value.get(), "ab", "nothing written while composing");
    assert_eq!(glyphs(&scene).len(), 4);

    writing::compose("");
    writing::type_text("か");
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(value.get(), "abか");
}

/// The line under what an input method composes.
fn mark(scene: &Scene) -> Rect {
    let mark = drawn(scene, 255).into_iter().find(|rect| rect.h <= 1.0);
    mark.unwrap_or_default()
}

fn restored(scene: &mut Scene, text: &str, at: usize, composing: Option<std::ops::Range<usize>>) {
    writing::restore(EditState {
        text: text.to_owned(),
        anchor: at,
        cursor: at,
        composing,
    });
    placing::flush(scene, 400.0, 200.0, 1.0);
}

#[test]
fn an_input_method_that_keeps_the_text_replaces_what_the_field_holds() {
    let mut scene = Scene::new();
    let value = signal(String::from("cr"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 200.0, 35.0);

    restored(&mut scene, "crab", 2, Some(0..4));

    assert_eq!(value.get(), "crab");
    let state = writing::text_input().expect("a focused field").state;
    assert_eq!(
        (state.text.as_str(), state.anchor, state.cursor),
        ("crab", 2, 2)
    );
    assert_eq!(state.composing, Some(0..4));
    let shown = glyphs(&scene);
    let line = mark(&scene);
    assert!(line.w > 0.0 && line.h >= 1.0);
    assert!(
        line.x <= shown[0].0.x + 1.0,
        "from the start of the composition"
    );
    let (caret, _) = marks(&scene);
    assert!(caret.w > 0.0, "the caret shows inside a composition");
    assert!(caret.x > line.x && caret.x < line.x + line.w);
}

#[test]
fn an_edit_made_here_ends_the_composition() {
    let mut scene = Scene::new();
    let value = signal(String::new());
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 100.0, 35.0);
    restored(&mut scene, "cra", 3, Some(0..3));
    let before = writing::fields_revision();

    typed(&mut scene, "b");

    assert_eq!(value.get(), "crab");
    assert_ne!(writing::fields_revision(), before, "the platform is told");
    let state = writing::text_input().expect("a focused field").state;
    assert_eq!(state.composing, None);
    assert_eq!(mark(&scene), Rect::default());
}

#[test]
fn a_restored_text_keeps_to_one_line_and_to_characters() {
    let mut scene = Scene::new();
    let value = signal(String::new());
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 100.0, 35.0);

    restored(&mut scene, "a\nb\u{1f980}", 5, Some(3..5));

    assert_eq!(value.get(), "a b\u{1f980}");
    let state = writing::text_input().expect("a focused field").state;
    assert_eq!(state.cursor, 3, "back to the start of the character");
    assert_eq!(state.composing, None, "half a character is no range");
}

#[test]
fn a_composition_at_the_cursor_is_told_with_the_text() {
    let mut scene = Scene::new();
    let value = signal(String::from("ab"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 200.0, 35.0);

    writing::compose("xy");
    placing::flush(&mut scene, 400.0, 200.0, 1.0);

    let state = writing::text_input().expect("a focused field").state;
    assert_eq!((state.text.as_str(), state.cursor), ("abxy", 4));
    assert_eq!(state.composing, Some(2..4));
    assert!(mark(&scene).w > 0.0);
    assert_eq!(value.get(), "ab", "the value waits for the commit");
}

#[test]
fn a_press_on_a_field_says_so() {
    let mut scene = Scene::new();
    let value = signal(String::new());
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);

    assert!(!gestures::pointer_down(&mut scene, 100.0, 35.0, true, 0.0));
    assert!(
        writing::text_input().is_none(),
        "the finger may be scrolling"
    );
    assert!(gestures::pointer_up(&scene, 100.0, 35.0, 0.1).field);
    assert!(writing::text_input().is_some());
    gestures::pointer_down(&mut scene, 390.0, 190.0, true, 1.0);
    assert!(!gestures::pointer_up(&scene, 390.0, 190.0, 1.1).field);
    assert!(writing::text_input().is_none());
    assert!(
        gestures::pointer_down(&mut scene, 100.0, 35.0, false, 2.0),
        "a mouse"
    );
}

fn password(value: Signal<String>) -> Element {
    column().fill().padding(20.0).child(
        text_input(value)
            .secure()
            .font_size(16.0)
            .color(INK)
            .padding(8.0)
            .width(200.0)
            .background(Rgba::WHITE),
    )
}

#[test]
fn a_secure_field_shows_a_mark_per_character() {
    let mut scene = Scene::new();
    let value = signal(String::from("s\u{e3}o"));
    mount(&mut scene, password(value), 400.0, 200.0, 1.0);

    let shown = glyphs(&scene);

    assert_eq!(shown.len(), 3);
    assert!(shown.windows(2).all(|pair| pair[0].0.w == pair[1].0.w));
}

#[test]
fn a_secure_field_edits_the_character_under_its_mark() {
    let mut scene = Scene::new();
    let value = signal(String::from("cr\u{e1}b"));
    mount(&mut scene, password(value), 400.0, 200.0, 1.0);
    let shown = glyphs(&scene);
    let between = (shown[2].0.x + shown[2].0.w + shown[3].0.x) / 2.0;

    press(&mut scene, between, 35.0);
    pressed(&mut scene, Key::Backspace);

    assert_eq!(value.get(), "crb");
    assert_eq!(glyphs(&scene).len(), 3);
    let (caret, _) = marks(&scene);
    assert!(caret.x > shown[1].0.x && caret.x < shown[2].0.x + shown[2].0.w);
}

#[test]
fn a_secure_field_is_neither_copied_nor_read_out() {
    let mut scene = Scene::new();
    let value = signal(String::from("abc"));
    mount(&mut scene, password(value), 400.0, 200.0, 1.0);
    press(&mut scene, 100.0, 35.0);
    let command = Modifiers {
        command: true,
        ..Modifiers::default()
    };

    writing::key(Key::Character('a'), command);
    writing::key(Key::Character('x'), command);

    assert_eq!(value.get(), "abc", "cutting takes nothing");
    let read = access::access();
    assert_eq!(read[0].value, "\u{2022}\u{2022}\u{2022}");
    let input = writing::text_input().expect("a focused field");
    assert!(input.secure);
    assert_eq!(
        input.state.text, "abc",
        "the platform's field holds the text"
    );
}

const COMMAND: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: true,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    alt: false,
    command: false,
};

/// A text area with room for some letters on each row, over a line for the rest of the screen.
fn area(value: Signal<String>) -> Element {
    text_area(value)
        .font_size(16.0)
        .line_height(20.0)
        .color(INK)
        .padding(8.0)
        .width(120.0)
        .background(Rgba::WHITE)
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 400.0, 200.0, 1.0);
    scene
}

fn with(scene: &mut Scene, key: Key, modifiers: Modifiers) {
    writing::key(key, modifiers);
    placing::flush(scene, 400.0, 200.0, 1.0);
}

fn cursor() -> usize {
    writing::text_input().expect("a focused field").state.cursor
}

/// The field's box, which is the only white quad.
fn boxed(scene: &Scene) -> Rect {
    let quads = scene.order().iter().map(|layer| &scene[*layer].quads);
    let quads = quads.flat_map(|store| store.rects().iter().zip(store.styles()));
    let mut white = quads.filter(|(_, style)| style.fill == Rgba::WHITE);
    *white.next().expect("the field's background").0
}

#[test]
fn an_area_wraps_its_text_and_grows_with_it() {
    let value = signal(String::from("one"));
    let mut scene = open(column().fill().child(area(value)));
    assert_eq!(boxed(&scene).h, 36.0, "a row and the padding");

    value.set("one two three four five".into());
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    let rows = (boxed(&scene).h - 16.0) / 20.0;
    assert!((2.0..=3.0).contains(&rows), "{rows} rows");

    value.set("a\nb\n\nc\n".into());
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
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
    let state = || writing::text_input().expect("a focused field").state;
    let mouse = |scene: &mut Scene, from: f32, to: f32, now: f64| {
        assert!(gestures::pointer_down(scene, from, 35.0, false, now));
        gestures::pointer_move(to, 35.0, now + 0.05);
        placing::flush(scene, 400.0, 200.0, 1.0);
        gestures::pointer_up(scene, to, 35.0, now + 0.1);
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

    gestures::pointer_down(&mut scene, 100.0, 20.0, true, 0.0);
    gestures::pointer_move(100.0, -40.0, 0.05);
    gestures::pointer_up(&scene, 100.0, -40.0, 0.1);

    assert!(writing::text_input().is_none());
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
    assert!(writing::text_input().is_some(), "to go on writing");
    press(&mut scene, 20.0, 96.0);
    assert!(writing::text_input().is_none());
}

#[test]
fn text_wider_than_its_field_follows_the_caret_inside_it() {
    let value = signal(String::new());
    let mut scene = open(field(value));
    press(&mut scene, 100.0, 35.0);
    typed(&mut scene, &"wide words ".repeat(8));

    let [x, _, width, _] = writing::caret().0.expect("a caret");
    let [left, _, wide, _] = writing::text_input().expect("a focused field").frame;
    assert!(
        x + width <= left + wide + 0.5 && x > left + wide - 12.0,
        "{x} at the end"
    );
    assert_eq!(boxed(&scene).h, 36.0, "on one row");

    pressed(&mut scene, Key::Home);
    let [x, ..] = writing::caret().0.expect("a caret");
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
    let [_, y, _, height] = writing::caret().0.expect("a caret");
    assert!(y >= 8.0 && y + height <= 68.5, "{y} is in sight");
    with(&mut scene, Key::Up, COMMAND);
    let [_, y, ..] = writing::caret().0.expect("a caret");
    assert_eq!(y, 8.0);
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
    let [_, y, ..] = writing::caret().0.expect("a caret");
    assert_eq!(y, 158.0, "in sight where it is");

    surroundings::set_safe_area(crate::Insets {
        bottom: 90.0,
        ..crate::Insets::default()
    });
    placing::flush(&mut scene, 400.0, 200.0, 1.0);

    let [_, y, _, height] = writing::caret().0.expect("a caret");
    assert!(y + height <= 110.0, "{y} is over the keyboard");
    assert!(y + height > 95.0, "{y} is no further than it takes");
    surroundings::set_safe_area(crate::Insets::default());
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
            writing::type_text("a");
            placing::flush(&mut scene, 400.0, 800.0, 3.0);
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

fn named(value: &str, focused: Signal<bool>) -> Element {
    text_input(signal(value.to_owned()))
        .font_size(16.0)
        .size(200.0, 40.0)
        .focused(focused)
}

/// What the field with the focus holds, and where its caret is.
fn focused() -> Option<(String, usize)> {
    let state = writing::text_input()?.state;
    Some((state.text, state.cursor))
}

#[test]
fn a_signal_gives_the_focus_and_follows_it() {
    let mut scene = Scene::new();
    let (first, second) = (signal(false), signal(true));
    let screen = column()
        .fill()
        .child(named("one", first))
        .child(named("three", second));
    mount(&mut scene, screen, 400.0, 200.0, 1.0);
    let told = || (first.get(), second.get());
    assert_eq!(focused(), Some(("three".into(), 5)));
    assert!(writing::take_summons() && !writing::take_summons());

    press(&mut scene, 100.0, 20.0);
    assert_eq!(focused().map(|(text, _)| text), Some("one".into()));
    assert_eq!(told(), (true, false));
    assert!(
        !writing::take_summons(),
        "a touch asks for the keyboard itself"
    );

    press(&mut scene, 100.0, 150.0);
    assert_eq!((focused(), told()), (None, (false, false)));

    batch(|| {
        first.set(true);
        second.set(true);
    });
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(focused(), Some(("three".into(), 5)));
    assert_eq!(told(), (false, true), "one field has it");

    second.set(false);
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!((focused(), told()), (None, (false, false)));
}

#[test]
fn a_field_that_goes_tells_that_it_had_the_focus() {
    let mut scene = Scene::new();
    let (open, outer) = (signal(true), signal(true));
    let screen = column()
        .fill()
        .child(show(move || open.get(), move || named("outer", outer)));
    mount(&mut scene, screen, 400.0, 200.0, 1.0);
    assert!(focused().is_some());
    open.set(false);
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!((focused(), outer.get()), (None, false));

    open.set(true);
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(focused(), None, "it comes back without it");

    let open = signal(true);
    let screen = column()
        .fill()
        .child(show(move || open.get(), || named("own", signal(true))));
    mounting::reset();
    let mut scene = Scene::new();
    mount(&mut scene, screen, 400.0, 200.0, 1.0);
    assert!(focused().is_some());
    open.set(false);
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(focused(), None, "a signal of its own goes with it");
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

#[test]
fn a_field_whose_color_follows_a_signal_writes_and_hints_in_it() {
    let (light, value) = (signal(true), signal(String::from("abc")));
    let ink = move || if light.get() { INK } else { Rgba::WHITE };
    let field = text_input(value)
        .placeholder("Name")
        .color(ink)
        .width(200.0);
    let mut scene = open(column().fill().padding(20.0).child(field));
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    let colors = |scene: &Scene| {
        glyphs(scene)
            .into_iter()
            .map(|(_, color)| color)
            .collect::<Vec<_>>()
    };
    assert_eq!(colors(&scene), [INK; 3]);

    light.set(false);
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(colors(&scene), [Rgba::WHITE; 3]);
    value.set(String::new());
    placing::flush(&mut scene, 400.0, 200.0, 1.0);
    let faint = Rgba::new(255, 255, 255, 102);
    assert!(
        colors(&scene).iter().all(|color| *color == faint),
        "{:?}",
        colors(&scene)
    );
}

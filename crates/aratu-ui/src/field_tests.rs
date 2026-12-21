use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::{EditState, Key, Modifiers};

use crate::{Signal, column, host, mount, signal, text_input};

const INK: Rgba = Rgba::rgb(20, 20, 20);

fn field(value: Signal<String>) -> crate::Element {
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

/// The caret and selection quads: the two quads right after the field's background.
fn marks(scene: &Scene) -> (Rect, Rect) {
    let store = &scene[scene.order()[0]].quads;
    (store.rects()[2], store.rects()[1])
}

fn press(scene: &mut Scene, x: f32, y: f32) {
    host::press(scene, x, y);
    host::flush(scene, 400.0, 200.0, 1.0);
}

fn typed(scene: &mut Scene, text: &str) {
    host::type_text(text);
    host::flush(scene, 400.0, 200.0, 1.0);
}

fn pressed(scene: &mut Scene, key: Key) {
    host::key(key, Modifiers::default());
    host::flush(scene, 400.0, 200.0, 1.0);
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
    host::flush(&mut scene, 400.0, 200.0, 1.0);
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
    let (area, blink) = host::caret();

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
    host::key(Key::Character('a'), command);
    host::flush(&mut scene, 400.0, 200.0, 1.0);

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

    host::compose("ka");
    host::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(value.get(), "ab", "nothing written while composing");
    assert_eq!(glyphs(&scene).len(), 4);

    host::compose("");
    host::type_text("か");
    host::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(value.get(), "abか");
}

/// The line under what an input method composes: the fourth quad of the field.
fn mark(scene: &Scene) -> Rect {
    scene[scene.order()[0]].quads.rects()[3]
}

fn restored(scene: &mut Scene, text: &str, at: usize, composing: Option<std::ops::Range<usize>>) {
    host::restore(EditState {
        text: text.to_owned(),
        anchor: at,
        cursor: at,
        composing,
    });
    host::flush(scene, 400.0, 200.0, 1.0);
}

#[test]
fn an_input_method_that_keeps_the_text_replaces_what_the_field_holds() {
    let mut scene = Scene::new();
    let value = signal(String::from("cr"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 200.0, 35.0);

    restored(&mut scene, "crab", 2, Some(0..4));

    assert_eq!(value.get(), "crab");
    let state = host::text_input().expect("a focused field").state;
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
    let before = host::fields_revision();

    typed(&mut scene, "b");

    assert_eq!(value.get(), "crab");
    assert_ne!(host::fields_revision(), before, "the platform is told");
    let state = host::text_input().expect("a focused field").state;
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
    let state = host::text_input().expect("a focused field").state;
    assert_eq!(state.cursor, 3, "back to the start of the character");
    assert_eq!(state.composing, None, "half a character is no range");
}

#[test]
fn a_composition_at_the_cursor_is_told_with_the_text() {
    let mut scene = Scene::new();
    let value = signal(String::from("ab"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 200.0, 35.0);

    host::compose("xy");
    host::flush(&mut scene, 400.0, 200.0, 1.0);

    let state = host::text_input().expect("a focused field").state;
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

    assert!(host::pointer_down(&mut scene, 100.0, 35.0, true, 0.0));
    assert!(host::text_input().is_some());
    assert!(!host::pointer_down(&mut scene, 390.0, 190.0, true, 0.1));
    assert!(host::text_input().is_none());
}

fn password(value: Signal<String>) -> crate::Element {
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

    host::key(Key::Character('a'), command);
    host::key(Key::Character('x'), command);

    assert_eq!(value.get(), "abc", "cutting takes nothing");
    let read = host::access_tree();
    assert_eq!(read[0].value, "\u{2022}\u{2022}\u{2022}");
    let input = host::text_input().expect("a focused field");
    assert!(input.secure);
    assert_eq!(
        input.state.text, "abc",
        "the platform's field holds the text"
    );
}

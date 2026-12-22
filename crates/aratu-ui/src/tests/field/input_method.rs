use aratu_scene::{Rect, Scene};
use aratu_shell::EditState;

use super::{drawn, field, glyphs, marks, press, typed};
use crate::host::{flush, testing, text_input};
use crate::{mount, signal};

#[test]
fn a_composition_shows_at_the_cursor_until_it_commits() {
    let mut scene = Scene::new();
    let value = signal(String::from("ab"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 210.0, 35.0);

    text_input::compose("ka");
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(value.get(), "ab", "nothing written while composing");
    assert_eq!(glyphs(&scene).len(), 4);

    text_input::compose("");
    text_input::type_text("か");
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(value.get(), "abか");
}

fn mark(scene: &Scene) -> Rect {
    let mark = drawn(scene, 255).into_iter().find(|rect| rect.h <= 1.0);
    mark.unwrap_or_default()
}

fn restored(scene: &mut Scene, text: &str, at: usize, composing: Option<std::ops::Range<usize>>) {
    text_input::restore(EditState {
        text: text.to_owned(),
        anchor: at,
        cursor: at,
        composing,
    });
    flush::flush(scene, 400.0, 200.0, 1.0);
}

#[test]
fn an_input_method_that_keeps_the_text_replaces_what_the_field_holds() {
    let mut scene = Scene::new();
    let value = signal(String::from("cr"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 200.0, 35.0);

    restored(&mut scene, "crab", 2, Some(0..4));

    assert_eq!(value.get(), "crab");
    let state = text_input::text_input().expect("a focused field").state;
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
    let before = text_input::fields_revision();

    typed(&mut scene, "b");

    assert_eq!(value.get(), "crab");
    assert_ne!(
        text_input::fields_revision(),
        before,
        "the platform is told"
    );
    let state = text_input::text_input().expect("a focused field").state;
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
    let state = text_input::text_input().expect("a focused field").state;
    assert_eq!(state.cursor, 3, "back to the start of the character");
    assert_eq!(state.composing, None, "half a character is no range");
}

#[test]
fn a_composition_at_the_cursor_is_told_with_the_text() {
    let mut scene = Scene::new();
    let value = signal(String::from("ab"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 200.0, 35.0);

    text_input::compose("xy");
    flush::flush(&mut scene, 400.0, 200.0, 1.0);

    let state = text_input::text_input().expect("a focused field").state;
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

    assert!(!testing::pointer_down(&mut scene, 100.0, 35.0, true, 0.0));
    assert!(
        text_input::text_input().is_none(),
        "the finger may be scrolling"
    );
    assert!(testing::pointer_up(&scene, 100.0, 35.0, 0.1).focuses_field);
    assert!(text_input::text_input().is_some());
    testing::pointer_down(&mut scene, 390.0, 190.0, true, 1.0);
    assert!(!testing::pointer_up(&scene, 390.0, 190.0, 1.1).focuses_field);
    assert!(text_input::text_input().is_none());
    assert!(
        testing::pointer_down(&mut scene, 100.0, 35.0, false, 2.0),
        "a mouse"
    );
}
